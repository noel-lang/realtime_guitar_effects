extern crate cpal;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use ringbuf::HeapRb;
use ringbuf::traits::{Split, Consumer, Producer};

fn main() {
	let host = cpal::default_host();

	let input_device = host.default_input_device().expect("Kein Input-Device gefunden!");
	let output_device = host.default_output_device().expect("no output device available");

    println!("Input:  {}", input_device.name().unwrap_or("Unbekannt".into()));
    println!("Output: {}", output_device.name().unwrap_or("Unbekannt".into()));

	let config: cpal::StreamConfig = input_device
		.default_input_config()
		.expect("Keine Input-Config verfügbar!")
		.into();

	println!("Sample Rate: {} Hz", config.sample_rate.0);
    println!("Channels: {}", config.channels);

	// 100ms
	// let buffer_size = (config.sample_rate.0 as usize / 10) * config.channels as usize;
    
	let buffer_size = (config.sample_rate.0 as usize / 50) * config.channels as usize;
	
	let ring = HeapRb::<f32>::new(buffer_size);

	let (mut producer, mut consumer) = ring.split();

	let input_stream = input_device
		.build_input_stream(
			&config,
			move |data: &[f32], _: &cpal::InputCallbackInfo| {
				for &sample in data {
					let _ = producer.try_push(sample);
				}
			},
			|err| eprintln!("Input-Fehler. {}", err),
			None
		)
		.expect("Input-Stream konnte nicht erstellt werden!");

		let output_stream = output_device
        .build_output_stream(
            &config,
            move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                // Für jedes Sample, das der Output braucht:
                for sample in data {
                    let clean = consumer.try_pop().unwrap_or(0.0);

					let threshold = 0.01;
					let gated = if clean.abs() < threshold { 0.0 } else { clean };

					let gain = 50.0;
					let driven = clean * gain;

					let distorted = driven.tanh();

					*sample = distorted;
                }
            },
            |err| eprintln!("Output-Fehler: {}", err),
            None,
        )
        .expect("Output-Stream konnte nicht erstellt werden!");

		input_stream.play().expect("Input-Stream startet nicht!");
		output_stream.play().expect("Output-Stream startet nicht!");

		println!("\n🎸 Audio-Passthrough läuft! Drücke Ctrl+C zum Beenden.\n");

		loop {
			std::thread::sleep(std::time::Duration::from_secs(1));
		}
}
