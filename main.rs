extern crate cpal;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use ringbuf::{HeapRb, traits::{Split, Consumer, Producer}};

// --- DSP CHANNEL STRUKTUR ---
struct GuitarChannel {
    // High-Pass State (Pre-Distortion)
    hp_in_prev: f32,
    hp_out_prev: f32,

    // Low-Pass States (Post-Distortion / Cab Sim)
    lp1_state: f32,
    lp2_state: f32,
}

impl GuitarChannel {
    fn new() -> Self {
        Self { 
            hp_in_prev: 0.0, 
            hp_out_prev: 0.0,
            lp1_state: 0.0,
            lp2_state: 0.0,
        }
    }

    fn process(&mut self, sample: f32) -> f32 {
        // 1. INPUT FILTER (High-Pass)
        // WICHTIG: Bass VOR der Verzerrung absenken. 
        // Sonst klingt es auf kleinen Speakern "furzig" und matschig.
        // Simuliert einen "Tube Screamer" Bass-Cut.
        let hp_alpha = 0.90; // Regelt, wie viel Bass wegkommt.
        let hp_out = hp_alpha * (self.hp_out_prev + sample - self.hp_in_prev);
        self.hp_in_prev = sample;
        self.hp_out_prev = hp_out;

        // 2. DRIVE / BOOST
        let drive_amount = 60.0; // Gain-Monster
        let boosted = hp_out * drive_amount;

        // 3. CLIPPING (The Distortion)
        // Soft Clipping mit tanh.
        // Wir machen es symmetrisch für einen dichteren, singenden Ton.
        let distorted = boosted.tanh();

        // 4. CAB SIMULATION (Low-Pass Kette)
        // Ein einzelner Filter reicht oft nicht. Wir schalten zwei hintereinander.
        // Das killt das "Brizzeln" (Fizz) in den Höhen.
        
        let lp_coeff = 0.12; // Je kleiner, desto dumpfer/dicker der Sound.
        
        // Filter Stufe 1
        self.lp1_state += lp_coeff * (distorted - self.lp1_state);
        
        // Filter Stufe 2 (filtert das Ergebnis von Stufe 1 nochmal)
        self.lp2_state += lp_coeff * (self.lp1_state - self.lp2_state);

        let cab_sound = self.lp2_state;

        // 5. OUTPUT VOLUME
        // Da wir vorher stark verstärkt haben, müssen wir hier leiser machen.
        let output = cab_sound * 0.8;

        output
    }
}

fn main() {
    let host = cpal::default_host();

    let input_device = host.default_input_device().expect("Kein Input gefunden!");
    let output_device = host.default_output_device().expect("Kein Output gefunden!");

    println!("Input:  {}", input_device.name().unwrap_or("?".into()));
    println!("Output: {}", output_device.name().unwrap_or("?".into()));

    // Wir versuchen, eine Standard-Config zu erzwingen, falls möglich
    let mut config: cpal::StreamConfig = input_device.default_input_config().unwrap().into();
    
    // Puffer-Größe: Wenn möglich, manuell setzen, sonst Standard nehmen.
    // Wir berechnen eine Buffer-Size für ca. 10-20ms Latenz.
    // Zu klein = Knacksen ("Abgehackt"). Zu groß = Verzögerung.
    let latency_samples = match config.sample_rate.0 {
        48000 => 512, // Standard bei 48kHz
        44100 => 512,
        _ => 1024,    // Sicherer Wert bei hohen Raten
    };
    
    // Manchmal erlaubt cpal keine feste Buffergröße, aber wir nutzen es für den RingBuffer
    let buffer_size = latency_samples * config.channels as u32;

    println!("Sample Rate: {}", config.sample_rate.0);
    
    // Ringbuffer: Groß genug machen, um Schwankungen aufzufangen!
    let ring = HeapRb::<f32>::new(buffer_size as usize * 16); 
    let (mut producer, mut consumer) = ring.split();

    // INPUT STREAM
    let input_stream = input_device.build_input_stream(
        &config,
        move |data: &[f32], _: &cpal::InputCallbackInfo| {
            for &sample in data {
                // Wenn voll, verwerfen wir das älteste Sample (besser als Crash)
                let _ = producer.try_push(sample); 
            }
        },
        |err| eprintln!("In-Err: {}", err),
        None
    ).unwrap();

    // States pro Kanal
    let channels_count = config.channels as usize;
    let mut channels: Vec<GuitarChannel> = (0..channels_count)
        .map(|_| GuitarChannel::new())
        .collect();

    // OUTPUT STREAM
    let output_stream = output_device.build_output_stream(
        &config,
        move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
            for frame in data.chunks_mut(channels_count) {
                // Wir holen Samples aus dem Ringbuffer.
                // Wenn keine da sind (Buffer Underrun), geben wir 0.0 aus.
                // Das ist oft der Grund für "abgehackten" Sound -> Buffer leer.
                
                for (i, sample) in frame.iter_mut().enumerate() {
                    let raw_input = consumer.try_pop().unwrap_or(0.0);
                    
                    if i < channels.len() {
                        *sample = channels[i].process(raw_input);
                    } else {
                        *sample = 0.0;
                    }
                }
            }
        },
        |err| eprintln!("Out-Err: {}", err),
        None,
    ).unwrap();

    input_stream.play().unwrap();
    output_stream.play().unwrap();

    println("\n🎸 TUBE SOUND LÄUFT! (Kein Gate, fester Gain)");
    println!("Tipp: Dreh den Gain am Scarlett so hoch, dass der Ring GRÜN leuchtet.");
    println!("Nutze 'cargo run --release' für gute Performance!");
    println!("Ctrl+C zum Beenden.\n");

    loop {
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
}

// Kleiner Hack für println ohne ! (Tippfehler-Korrektur in Gedanken)
fn println(s: &str) {
    std::println!("{}", s);
}