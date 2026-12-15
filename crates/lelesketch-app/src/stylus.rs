//! Native Linux X11 XInput2 stylus pressure reader (`winit` 0.30 omits X11 tablet pressure).

#[cfg(target_os = "linux")]
mod imp {
    use std::collections::HashMap;
    use std::ffi::{CStr, c_void};
    use std::ptr;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
    use std::thread;
    use std::time::Instant;

    use x11_dl::{xinput2, xlib};

    #[derive(Clone, Copy)]
    struct PressureAxis {
        valuator_num: i32,
        min: f64,
        max: f64,
    }

    pub(crate) struct StylusShared {
        start: Instant,
        pressure_bits: AtomicU32,
        last_packet_ms: AtomicU64,
    }

    pub(crate) struct StylusMonitor {
        shared: Arc<StylusShared>,
    }

    impl StylusMonitor {
        pub(crate) fn start() -> Self {
            let shared = Arc::new(StylusShared {
                start: Instant::now(),
                pressure_bits: AtomicU32::new(1.0_f32.to_bits()),
                last_packet_ms: AtomicU64::new(0),
            });
            let bg = Arc::clone(&shared);
            let _ = thread::Builder::new()
                .name("lelesketch-x11-stylus".to_owned())
                .spawn(move || run_xinput2_loop(&bg));
            Self { shared }
        }

        pub(crate) fn recent_pressure(&self) -> Option<f32> {
            let last_ms = self.shared.last_packet_ms.load(Ordering::Relaxed);
            if last_ms == 0 {
                return None;
            }
            let now_ms = self.shared.start.elapsed().as_millis() as u64 + 1;
            if now_ms.saturating_sub(last_ms) <= 180 {
                Some(f32::from_bits(
                    self.shared.pressure_bits.load(Ordering::Relaxed),
                ))
            } else {
                None
            }
        }
    }

    fn query_pressure_axes(
        xlib: &xlib::Xlib,
        xi: &xinput2::XInput2,
        display: *mut xlib::Display,
    ) -> HashMap<i32, PressureAxis> {
        let mut axes = HashMap::new();
        let mut num_devices = 0;
        let devices =
            unsafe { (xi.XIQueryDevice)(display, xinput2::XIAllDevices, &mut num_devices) };
        if devices.is_null() || num_devices <= 0 {
            return axes;
        }

        let dev_slice = unsafe { std::slice::from_raw_parts(devices, num_devices as usize) };
        for dev in dev_slice {
            // Focus on physical/floating slave pointer devices (or tablet styli)
            if dev._use == xinput2::XIMasterKeyboard || dev._use == xinput2::XISlaveKeyboard {
                continue;
            }
            if dev.classes.is_null() || dev.num_classes <= 0 {
                continue;
            }
            let classes =
                unsafe { std::slice::from_raw_parts(dev.classes, dev.num_classes as usize) };
            for &cls_ptr in classes {
                if cls_ptr.is_null() {
                    continue;
                }
                let any = unsafe { &*cls_ptr };
                if any._type != xinput2::XIValuatorClass {
                    continue;
                }
                let val_info = unsafe { &*(cls_ptr as *const xinput2::XIValuatorClassInfo) };
                if val_info.label == 0 || val_info.max <= val_info.min {
                    continue;
                }
                let name_ptr = unsafe { (xlib.XGetAtomName)(display, val_info.label) };
                if name_ptr.is_null() {
                    continue;
                }
                let is_pressure = unsafe { CStr::from_ptr(name_ptr) }
                    .to_str()
                    .is_ok_and(|s| s.to_ascii_lowercase().contains("pressure"));
                unsafe { (xlib.XFree)(name_ptr as *mut c_void) };
                if is_pressure {
                    axes.insert(
                        dev.deviceid,
                        PressureAxis {
                            valuator_num: val_info.number,
                            min: val_info.min,
                            max: val_info.max,
                        },
                    );
                    break;
                }
            }
        }
        unsafe { (xi.XIFreeDeviceInfo)(devices) };
        axes
    }

    fn run_xinput2_loop(shared: &StylusShared) {
        let Ok(xlib) = xlib::Xlib::open() else {
            return;
        };
        let Ok(xi) = xinput2::XInput2::open() else {
            return;
        };
        let display = unsafe { (xlib.XOpenDisplay)(ptr::null()) };
        if display.is_null() {
            return;
        }

        let mut xi_opcode = 0;
        let mut first_ev = 0;
        let mut first_err = 0;
        let ext_name = c"XInputExtension";
        let has_xi = unsafe {
            (xlib.XQueryExtension)(
                display,
                ext_name.as_ptr(),
                &mut xi_opcode,
                &mut first_ev,
                &mut first_err,
            )
        };
        if has_xi == 0 {
            unsafe { (xlib.XCloseDisplay)(display) };
            return;
        }

        let mut major = 2;
        let mut minor = 2;
        if unsafe { (xi.XIQueryVersion)(display, &mut major, &mut minor) } != 0 {
            unsafe { (xlib.XCloseDisplay)(display) };
            return;
        }

        let root = unsafe { (xlib.XDefaultRootWindow)(display) };
        let mut mask = [0u8; 4];
        xinput2::XISetMask(&mut mask, xinput2::XI_RawMotion);
        xinput2::XISetMask(&mut mask, xinput2::XI_RawButtonPress);
        xinput2::XISetMask(&mut mask, xinput2::XI_HierarchyChanged);
        xinput2::XISetMask(&mut mask, xinput2::XI_DeviceChanged);

        let mut ev_mask = xinput2::XIEventMask {
            deviceid: xinput2::XIAllDevices,
            mask_len: mask.len() as i32,
            mask: mask.as_mut_ptr(),
        };
        unsafe {
            (xi.XISelectEvents)(display, root, &mut ev_mask, 1);
            (xlib.XFlush)(display);
        }

        let mut axes = query_pressure_axes(&xlib, &xi, display);
        let mut event = xlib::XEvent { pad: [0; 24] };

        loop {
            unsafe { (xlib.XNextEvent)(display, &mut event) };
            let ev_type = unsafe { event.type_ };
            if ev_type != xlib::GenericEvent {
                continue;
            }
            let cookie = unsafe { &mut event.generic_event_cookie };
            if cookie.extension != xi_opcode {
                continue;
            }
            if unsafe { (xlib.XGetEventData)(display, cookie) } == 0 {
                continue;
            }

            match cookie.evtype {
                xinput2::XI_HierarchyChanged | xinput2::XI_DeviceChanged => {
                    axes = query_pressure_axes(&xlib, &xi, display);
                }
                xinput2::XI_RawMotion | xinput2::XI_RawButtonPress => {
                    if !cookie.data.is_null() {
                        let raw = unsafe { &*(cookie.data as *const xinput2::XIRawEvent) };
                        if let Some(axis) = axes.get(&raw.deviceid) {
                            let val_state = &raw.valuators;
                            if !val_state.mask.is_null()
                                && !val_state.values.is_null()
                                && val_state.mask_len > 0
                            {
                                let mask_slice = unsafe {
                                    std::slice::from_raw_parts(
                                        val_state.mask,
                                        val_state.mask_len as usize,
                                    )
                                };
                                let vnum = axis.valuator_num;
                                if vnum >= 0
                                    && ((vnum >> 3) as usize) < mask_slice.len()
                                    && xinput2::XIMaskIsSet(mask_slice, vnum)
                                {
                                    let mut idx = 0usize;
                                    for bit in 0..vnum {
                                        if xinput2::XIMaskIsSet(mask_slice, bit) {
                                            idx += 1;
                                        }
                                    }
                                    let val = unsafe { *val_state.values.add(idx) };
                                    let norm = ((val - axis.min) / (axis.max - axis.min))
                                        .clamp(0.0, 1.0)
                                        as f32;
                                    shared
                                        .pressure_bits
                                        .store(norm.to_bits(), Ordering::Relaxed);
                                    let ms = shared.start.elapsed().as_millis() as u64 + 1;
                                    shared.last_packet_ms.store(ms, Ordering::Relaxed);
                                }
                            }
                        }
                    }
                }
                _ => {}
            }

            unsafe { (xlib.XFreeEventData)(display, cookie) };
        }
    }
}

#[cfg(not(target_os = "linux"))]
mod imp {
    pub(crate) struct StylusMonitor;

    impl StylusMonitor {
        pub(crate) fn start() -> Self {
            Self
        }

        pub(crate) fn recent_pressure(&self) -> Option<f32> {
            None
        }
    }
}

pub(crate) use imp::StylusMonitor;
