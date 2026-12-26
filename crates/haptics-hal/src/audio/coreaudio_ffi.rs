use core::ffi::{c_void, CStr};
use core::ptr::NonNull;

use haptics_core::ports::HapticError;
use objc2::rc::Retained;
use objc2::AnyThread;
use objc2_core_audio::{
    kAudioAggregateDeviceIsPrivateKey, kAudioAggregateDeviceNameKey,
    kAudioAggregateDeviceTapAutoStartKey, kAudioAggregateDeviceTapListKey,
    kAudioAggregateDeviceUIDKey, kAudioSubTapDriftCompensationKey, kAudioSubTapUIDKey,
    AudioDeviceCreateIOProcID, AudioDeviceDestroyIOProcID, AudioDeviceIOProc, AudioDeviceIOProcID,
    AudioDeviceStart, AudioDeviceStop, AudioHardwareCreateAggregateDevice,
    AudioHardwareCreateProcessTap, AudioHardwareDestroyAggregateDevice,
    AudioHardwareDestroyProcessTap, AudioObjectID, CATapDescription,
};
use objc2_core_foundation::{CFArray, CFDictionary, CFNumber, CFRetained, CFString, CFType};
use objc2_foundation::{NSArray, NSNumber};

use crate::audio::coreaudio_bridge::aggregate_device_uid;
use crate::audio::platform::macos_tcc_permission_hint;

const STATUS_OK: i32 = 0;

/// Owns a CoreAudio process tap, its private aggregate device, and active IOProc handle.
pub struct CoreAudioTapHandle {
    tap_id: AudioObjectID,
    aggregate_id: AudioObjectID,
    io_proc_id: AudioDeviceIOProcID,
}

impl CoreAudioTapHandle {
    pub fn create_global_stereo_tap(
        io_proc: AudioDeviceIOProc,
        client_data: *mut c_void,
    ) -> Result<Self, HapticError> {
        let (tap_id, tap_uid) = create_process_tap()?;
        let aggregate_id = match create_private_aggregate(&tap_uid) {
            Ok(id) => id,
            Err(err) => {
                destroy_tap(tap_id);
                return Err(err);
            }
        };
        let io_proc_id = match create_io_proc(aggregate_id, io_proc, client_data) {
            Ok(id) => id,
            Err(err) => {
                destroy_aggregate_and_tap(aggregate_id, tap_id);
                return Err(err);
            }
        };
        Ok(Self {
            tap_id,
            aggregate_id,
            io_proc_id,
        })
    }

    pub fn start(&self) -> Result<(), HapticError> {
        // SAFETY: `aggregate_id` and `io_proc_id` are live CoreAudio handles owned by self.
        let status = unsafe { AudioDeviceStart(self.aggregate_id, self.io_proc_id) };
        if status != STATUS_OK {
            return Err(map_os_status("AudioDeviceStart", status));
        }
        Ok(())
    }

    pub fn stop(&self) {
        // SAFETY: Stopping a valid device and IOProc pair is safe before destruction.
        unsafe {
            AudioDeviceStop(self.aggregate_id, self.io_proc_id);
        }
    }
}

impl Drop for CoreAudioTapHandle {
    fn drop(&mut self) {
        self.stop();
        if self.io_proc_id.is_some() {
            // SAFETY: `io_proc_id` was created for this aggregate device and is destroyed once.
            unsafe {
                AudioDeviceDestroyIOProcID(self.aggregate_id, self.io_proc_id);
            }
        }
        // SAFETY: `aggregate_id` and `tap_id` are live handles destroyed exactly once here.
        unsafe {
            AudioHardwareDestroyAggregateDevice(self.aggregate_id);
            AudioHardwareDestroyProcessTap(self.tap_id);
        }
    }
}

fn create_process_tap() -> Result<(AudioObjectID, String), HapticError> {
    objc2::rc::autoreleasepool(|_| {
        let excluded: Retained<NSArray<NSNumber>> = NSArray::new();
        // SAFETY: `excluded` is an empty NSArray of NSNumber AudioObjectIDs and `alloc()`
        // returns a fresh uninitialized CATapDescription for this init method.
        let desc = unsafe {
            CATapDescription::initStereoGlobalTapButExcludeProcesses(
                CATapDescription::alloc(),
                &excluded,
            )
        };
        let mut tap_id: AudioObjectID = 0;
        // SAFETY: `desc` is a live CATapDescription and `tap_id` is a valid writable pointer.
        let status = unsafe { AudioHardwareCreateProcessTap(Some(&*desc), &mut tap_id) };
        if status != STATUS_OK || tap_id == 0 {
            return Err(map_os_status("AudioHardwareCreateProcessTap", status));
        }
        // SAFETY: `desc` is a live CATapDescription created above.
        let tap_uid = unsafe { desc.UUID() }.UUIDString().to_string();
        Ok((tap_id, tap_uid))
    })
}

fn create_io_proc(
    aggregate_id: AudioObjectID,
    io_proc: AudioDeviceIOProc,
    client_data: *mut c_void,
) -> Result<AudioDeviceIOProcID, HapticError> {
    let mut io_proc_id: AudioDeviceIOProcID = None;
    // SAFETY: `aggregate_id` is live, `io_proc` and `client_data` stay valid until Drop
    // destroys the proc, and `io_proc_id` is a valid writable pointer.
    let status = unsafe {
        AudioDeviceCreateIOProcID(
            aggregate_id,
            io_proc,
            client_data,
            NonNull::from(&mut io_proc_id),
        )
    };
    if status != STATUS_OK {
        return Err(map_os_status("AudioDeviceCreateIOProcID", status));
    }
    Ok(io_proc_id)
}

fn destroy_tap(tap_id: AudioObjectID) {
    // SAFETY: `tap_id` is a live process tap created by AudioHardwareCreateProcessTap.
    unsafe {
        AudioHardwareDestroyProcessTap(tap_id);
    }
}

fn destroy_aggregate_and_tap(aggregate_id: AudioObjectID, tap_id: AudioObjectID) {
    // SAFETY: Both IDs are live handles created in create_global_stereo_tap.
    unsafe {
        AudioHardwareDestroyAggregateDevice(aggregate_id);
        AudioHardwareDestroyProcessTap(tap_id);
    }
}

fn create_private_aggregate(tap_uid: &str) -> Result<AudioObjectID, HapticError> {
    let name = CFString::from_str("MX4 Haptics Private Tap");
    let uid = CFString::from_str(&aggregate_device_uid(tap_uid));
    let one = CFNumber::new_i32(1);
    let sub_dict = build_tap_sub_dictionary(tap_uid, &one);
    let tap_list = CFArray::from_retained_objects(&[sub_dict]);
    let keys = aggregate_keys();
    let key_refs = [&*keys[0], &*keys[1], &*keys[2], &*keys[3], &*keys[4]];
    let vals: [&CFType; 5] = [
        name.as_ref(),
        uid.as_ref(),
        one.as_ref(),
        one.as_ref(),
        tap_list.as_ref(),
    ];
    let dict = CFDictionary::<CFString, CFType>::from_slices(&key_refs, &vals);
    let mut aggregate_id: AudioObjectID = 0;
    // SAFETY: `dict` holds valid aggregate-device keys and values, and `aggregate_id` is writable.
    let status = unsafe {
        AudioHardwareCreateAggregateDevice(dict.as_opaque(), NonNull::from(&mut aggregate_id))
    };
    if status != STATUS_OK || aggregate_id == 0 {
        return Err(map_os_status("AudioHardwareCreateAggregateDevice", status));
    }
    Ok(aggregate_id)
}

fn build_tap_sub_dictionary(
    tap_uid: &str,
    one: &CFNumber,
) -> CFRetained<CFDictionary<CFString, CFType>> {
    let sub_uid = CFString::from_str(tap_uid);
    let keys = [
        cf_key(kAudioSubTapUIDKey),
        cf_key(kAudioSubTapDriftCompensationKey),
    ];
    let key_refs = [&*keys[0], &*keys[1]];
    let vals: [&CFType; 2] = [sub_uid.as_ref(), one.as_ref()];
    CFDictionary::<CFString, CFType>::from_slices(&key_refs, &vals)
}

fn aggregate_keys() -> [CFRetained<CFString>; 5] {
    [
        cf_key(kAudioAggregateDeviceNameKey),
        cf_key(kAudioAggregateDeviceUIDKey),
        cf_key(kAudioAggregateDeviceIsPrivateKey),
        cf_key(kAudioAggregateDeviceTapAutoStartKey),
        cf_key(kAudioAggregateDeviceTapListKey),
    ]
}

fn cf_key(key: &'static CStr) -> CFRetained<CFString> {
    let text: &'static str = key.to_str().unwrap_or_default();
    CFString::from_static_str(text)
}

fn map_os_status(op: &str, status: i32) -> HapticError {
    let msg = format!("{op} failed with OSStatus {status}");
    if status == -50 || status == -1 {
        return HapticError::PermissionDenied(macos_tcc_permission_hint(&msg));
    }
    HapticError::AudioUnavailable(msg)
}
