//! The board's USB serial port: log lines and packets out, and a way into
//! the boot loader.
//!
//! The board shows up as a CDC-ACM serial port (`COM` on Windows,
//! `/dev/ttyACM` on Linux), with Raspberry Pi's vendor ID and the product
//! ID the Pico SDK uses for its serial port. Everything the board sends is
//! text lines:
//!
//! - log lines and fault lines, as the simulator prints them;
//! - bytes written to `usb`, as `#<ns> <hex>`: when they were written and
//!   the bytes, which the ground side on the PC reassembles into packets
//!   (`aether monitor`).
//!
//! What the PC sends waits in a 256-byte buffer until `usb.read` takes it;
//! when that's full, more is dropped. (`aether monitor` doesn't send
//! anything yet.)
//!
//! Lines wait in a 4 KiB buffer until the PC reads them. When it's full, a
//! log line is dropped and `usb.write` returns `Busy`, as a full UART does
//! on SimSat. With no PC listening, the buffer fills and stays full.
//!
//! Opening the port at 1200 baud and closing it (the convention Arduino
//! and the Pico SDK use) restarts the board into its USB boot loader, which
//! is how `aether flash` gets a running board ready for a new program.
//!
//! The USB controller's interrupt drives the port; the rest of the runtime
//! only queues bytes, with interrupts masked.

use core::cell::RefCell;

use cortex_m::interrupt::{self, Mutex};
use rp2040_hal as hal;
use usb_device::class_prelude::UsbBusAllocator;
use usb_device::prelude::*;
use usbd_serial::SerialPort;

type Bus = hal::usb::UsbBus;

/// The bytes waiting to go to the PC.
const BUFFER: usize = 4096;

struct Queue {
    bytes: [u8; BUFFER],
    head: usize,
    len: usize,
}

impl Queue {
    fn space(&self) -> usize {
        BUFFER - self.len
    }

    fn push(&mut self, data: &[u8]) {
        for &b in data {
            self.bytes[(self.head + self.len) % BUFFER] = b;
            self.len += 1;
        }
    }

    /// The oldest bytes, as one contiguous run.
    fn front(&self) -> &[u8] {
        let end = (self.head + self.len).min(BUFFER);
        &self.bytes[self.head..end]
    }

    fn pop(&mut self, n: usize) {
        self.head = (self.head + n) % BUFFER;
        self.len -= n;
    }
}

struct Port {
    device: UsbDevice<'static, Bus>,
    serial: SerialPort<'static, Bus>,
}

static QUEUE: Mutex<RefCell<Queue>> = Mutex::new(RefCell::new(Queue {
    bytes: [0; BUFFER],
    head: 0,
    len: 0,
}));
static PORT: Mutex<RefCell<Option<Port>>> = Mutex::new(RefCell::new(None));

/// What the PC sent, until `usb.read` takes it.
const RX_BUFFER: usize = 256;
struct Received {
    bytes: [u8; RX_BUFFER],
    head: usize,
    len: usize,
}
static RECEIVED: Mutex<RefCell<Received>> = Mutex::new(RefCell::new(Received {
    bytes: [0; RX_BUFFER],
    head: 0,
    len: 0,
}));

/// Moves what the PC has sent into `buf`, as much as fits; returns how
/// many bytes.
pub fn read(buf: &mut [u8]) -> usize {
    interrupt::free(|cs| {
        let mut r = RECEIVED.borrow(cs).borrow_mut();
        let n = r.len.min(buf.len());
        for b in buf.iter_mut().take(n) {
            *b = r.bytes[r.head];
            r.head = (r.head + 1) % RX_BUFFER;
            r.len -= 1;
        }
        n
    })
}
static mut BUS: Option<UsbBusAllocator<Bus>> = None;

/// Starts the USB device and its interrupt.
pub fn start(bus: Bus) {
    // The allocator must outlive the device, so it lives in a static. This
    // runs once, before the interrupt is enabled.
    let slot = &raw mut BUS;
    let bus: &'static UsbBusAllocator<Bus> = unsafe { (*slot).insert(UsbBusAllocator::new(bus)) };
    let serial = SerialPort::new(bus);
    let Ok(builder) =
        UsbDeviceBuilder::new(bus, UsbVidPid(0x2e8a, 0x000a)).strings(&[StringDescriptors::default()
            .manufacturer("Aether")
            .product("Aether on Shrike-Lite")
            .serial_number("AETHER")])
    else {
        return;
    };
    let device = builder.device_class(usbd_serial::USB_CLASS_CDC).build();
    interrupt::free(|cs| *PORT.borrow(cs).borrow_mut() = Some(Port { device, serial }));
    unsafe { cortex_m::peripheral::NVIC::unmask(hal::pac::Interrupt::USBCTRL_IRQ) };
}

/// Queues a line, adding the newline; dropped if the buffer is full.
pub fn line(text: &str) {
    interrupt::free(|cs| {
        let mut q = QUEUE.borrow(cs).borrow_mut();
        if q.space() > text.len() {
            q.push(text.as_bytes());
            q.push(b"\n");
        }
        drop(q);
        send(cs);
    });
}

/// Queues `#<ns> <hex>` for bytes written to `usb` at `t`. False, having
/// queued nothing, if they don't fit.
pub fn packet(t: i64, data: &[u8]) -> bool {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut stamp = crate::fmt::Line::new();
    let _ = core::fmt::Write::write_fmt(&mut stamp, format_args!("#{t} "));
    interrupt::free(|cs| {
        let mut q = QUEUE.borrow(cs).borrow_mut();
        if q.space() < stamp.as_str().len() + 2 * data.len() + 1 {
            return false;
        }
        q.push(stamp.as_str().as_bytes());
        for &b in data {
            q.push(&[HEX[usize::from(b >> 4)], HEX[usize::from(b & 15)]]);
        }
        q.push(b"\n");
        drop(q);
        send(cs);
        true
    })
}

/// Hands the serial port as many queued bytes as it takes.
fn send(cs: &interrupt::CriticalSection) {
    let mut port = PORT.borrow(cs).borrow_mut();
    let Some(port) = port.as_mut() else { return };
    let mut q = QUEUE.borrow(cs).borrow_mut();
    while q.len > 0 {
        match port.serial.write(q.front()) {
            Ok(n) if n > 0 => q.pop(n),
            _ => break,
        }
    }
}

/// The USB controller's interrupt: services the bus, sends what's queued,
/// keeps what the PC sends for `usb.read`, and enters the boot loader on a
/// 1200-baud touch.
pub unsafe extern "C" fn interrupt() {
    interrupt::free(|cs| {
        {
            let mut port = PORT.borrow(cs).borrow_mut();
            let Some(port) = port.as_mut() else { return };
            if port.device.poll(&mut [&mut port.serial]) {
                let mut chunk = [0u8; 64];
                if let Ok(n) = port.serial.read(&mut chunk) {
                    let mut r = RECEIVED.borrow(cs).borrow_mut();
                    for &b in &chunk[..n] {
                        if r.len < RX_BUFFER {
                            let i = (r.head + r.len) % RX_BUFFER;
                            r.bytes[i] = b;
                            r.len += 1;
                        }
                    }
                }
            }
            if port.serial.line_coding().data_rate() == 1200 && !port.serial.dtr() {
                hal::rom_data::reset_to_usb_boot(0, 0);
            }
        }
        send(cs);
    });
}
