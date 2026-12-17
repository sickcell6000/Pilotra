//! B1 measurement-only image. Only UART TX and a status LED change.
//! No command receiver. K1/K2, loads and pilot command stay low.
//! SECC low selects the negative rail while the isolated analog supplies run.
#![no_std]
#![no_main]
use embedded_hal::digital::{InputPin, OutputPin};
use embedded_hal_02::adc::OneShot;
use fugit::{ExtU32, RateExtU32};
use pilot_b1_sense::observation::{Frame, Pins, ADC_INVALID, INPUT_UNSTABLE, SAMPLE_GAP};
use rp_pico::hal::{
    self as hal,
    clocks::Clock,
    pac,
    uart::{DataBits, StopBits, UartConfig},
    Timer, Watchdog,
};

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {
        cortex_m::asm::nop()
    }
}
type Port = (
    hal::gpio::Pin<hal::gpio::bank0::Gpio12, hal::gpio::FunctionUart, hal::gpio::PullNone>,
    hal::gpio::Pin<hal::gpio::bank0::Gpio13, hal::gpio::FunctionUart, hal::gpio::PullNone>,
);
fn read(pin: &mut impl InputPin) -> u8 {
    pin.is_high().unwrap_or(true) as u8
}
fn elapsed(timer: &Timer, from: u32) -> u32 {
    timer.get_counter_low().wrapping_sub(from)
}
#[rp_pico::entry]
fn main() -> ! {
    let mut dp = pac::Peripherals::take().unwrap();
    let mut wd = Watchdog::new(dp.WATCHDOG);
    let clocks = hal::clocks::init_clocks_and_plls(
        rp_pico::XOSC_CRYSTAL_FREQ,
        dp.XOSC,
        dp.CLOCKS,
        dp.PLL_SYS,
        dp.PLL_USB,
        &mut dp.RESETS,
        &mut wd,
    )
    .ok()
    .unwrap();
    let timer = Timer::new(dp.TIMER, &mut dp.RESETS, &clocks);
    let sio = hal::Sio::new(dp.SIO);
    let p = rp_pico::Pins::new(dp.IO_BANK0, dp.PADS_BANK0, sio.gpio_bank0, &mut dp.RESETS);
    // On EVCC GP0/1 and on SECC GP17 are unconnected. Always initialize low.
    let _k1 = p
        .gpio0
        .into_push_pull_output_in_state(hal::gpio::PinState::Low);
    let _k2 = p
        .gpio1
        .into_push_pull_output_in_state(hal::gpio::PinState::Low);
    let _pilot = p
        .gpio16
        .into_push_pull_output_in_state(hal::gpio::PinState::Low);
    let _extra = p
        .gpio17
        .into_push_pull_output_in_state(hal::gpio::PinState::Low);
    let mut led = p.gpio22.into_push_pull_output();
    let mut p2 = p.gpio2.into_pull_up_input();
    let mut p3 = p.gpio3.into_pull_up_input();
    let mut p6 = p.gpio6.into_floating_input();
    let mut p7 = p.gpio7.into_floating_input();
    let mut p8 = p.gpio8.into_floating_input();
    let mut p9 = p.gpio9.into_floating_input();
    let mut p10 = p.gpio10.into_pull_down_input();
    let mut p11 = p.gpio11.into_pull_down_input();
    let mut pins = || {
        Pins(
            read(&mut p10)
                | (read(&mut p11) << 1)
                | (read(&mut p6) << 2)
                | (read(&mut p7) << 3)
                | (read(&mut p8) << 4)
                | (read(&mut p9) << 5)
                | (read(&mut p2) << 6)
                | (read(&mut p3) << 7),
        )
    };
    let mut edge = p.gpio18.into_floating_input();
    let mut adc = hal::Adc::new(dp.ADC, &mut dp.RESETS);
    let mut cp = hal::adc::AdcPin::new(p.gpio26.into_floating_input()).unwrap();
    let mut pp = hal::adc::AdcPin::new(p.gpio27.into_floating_input()).unwrap();
    let mut rail = hal::adc::AdcPin::new(p.gpio28.into_floating_input()).unwrap();
    let ports: Port = (p.gpio12.reconfigure(), p.gpio13.reconfigure());
    let uart = hal::uart::UartPeripheral::new(dp.UART0, ports, &mut dp.RESETS)
        .enable(
            UartConfig::new(115200.Hz(), DataBits::Eight, None, StopBits::One),
            clocks.peripheral_clock.freq(),
        )
        .unwrap();
    let mut seq = 0u32;
    wd.start(500_000u32.micros());
    let power_on = timer.get_counter_low();
    while elapsed(&timer, power_on) < 20_000 {
        cortex_m::asm::nop()
    }
    loop {
        let mut frame = Frame {
            pins: pins(),
            seq,
            cp_min: 4095,
            ms: (timer.get_counter().ticks() / 1000) as u32,
            ..Frame::default()
        };
        let start = timer.get_counter_low();
        let mut initial = true;
        let mut last = read(&mut edge);
        let mut rising = 0;
        let mut sample = start;
        let mut code: u16;
        // Diagnostic ranges only. Sampling is polled. It cannot guarantee high quality pulse timing.
        let _: u16 = nb::block!(adc.read(&mut cp)).unwrap();
        while elapsed(&timer, start) < 50_000 {
            code = nb::block!(adc.read(&mut cp)).unwrap();
            if code > 4095 {
                frame.fault |= ADC_INVALID;
                code = 0;
            }
            frame.cp_min = frame.cp_min.min(code);
            frame.cp_max = frame.cp_max.max(code);
            let now = timer.get_counter_low();
            if now.wrapping_sub(sample) > 25 {
                frame.fault |= SAMPLE_GAP
            }
            sample = now;
            let v = read(&mut edge);
            if v != last {
                if v != 0 {
                    if !initial {
                        frame.period = now.wrapping_sub(rising).min(65535) as u16;
                    }
                    rising = now;
                    initial = false;
                } else if !initial {
                    frame.high = now.wrapping_sub(rising).min(65535) as u16;
                    frame.pulses = frame.pulses.saturating_add(1);
                }
                last = v;
            }
        }
        let _: u16 = nb::block!(adc.read(&mut pp)).unwrap();
        frame.pp = nb::block!(adc.read(&mut pp)).unwrap();
        let _: u16 = nb::block!(adc.read(&mut rail)).unwrap();
        frame.supply = nb::block!(adc.read(&mut rail)).unwrap();
        if frame.pins != pins() {
            frame.fault |= INPUT_UNSTABLE;
        }
        if frame.pins.role().is_some() && frame.fault == 0 && (seq % 20) < 2 {
            led.set_high().unwrap()
        } else {
            led.set_low().unwrap()
        }
        uart.write_full_blocking(&frame.encode());
        seq = seq.wrapping_add(1);
        wd.feed();
    }
}
