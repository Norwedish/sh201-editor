//! Configuration Manager calls: listing device nodes, reading their
//! properties, and scanning for hardware changes.

use std::ptr;

use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GETIDLIST_FILTER_ENUMERATOR, CM_GETIDLIST_FILTER_PRESENT, CM_Get_DevNode_PropertyW,
    CM_Get_DevNode_Status, CM_Get_Device_ID_List_SizeW, CM_Get_Device_ID_ListW,
    CM_LOCATE_DEVNODE_NORMAL, CM_LOCATE_DEVNODE_PHANTOM, CM_Locate_DevNodeW,
    CM_REENUMERATE_SYNCHRONOUS, CM_Reenumerate_DevNode, CONFIGRET, CR_BUFFER_SMALL,
    CR_NO_SUCH_VALUE, CR_SUCCESS, DN_HAS_PROBLEM,
};
use windows_sys::Win32::Devices::Properties::{
    DEVPKEY_Device_DriverInfPath, DEVPKEY_Device_HardwareIds, DEVPKEY_Device_LocationInfo,
    DEVPKEY_Device_Service, DEVPROP_TYPE_STRING, DEVPROP_TYPE_STRING_LIST, DEVPROPTYPE,
};
use windows_sys::Win32::Foundation::DEVPROPKEY;

use super::wide;
use crate::node::{DeviceNode, Driver, PnpError, lists_id, string_list, string_until_nul};

/// Tries at reading the device ID list, which can grow between asking for
/// its size and reading it.
const LIST_ATTEMPTS: usize = 3;

/// The USB device nodes: only those plugged in, or all that Windows knows.
/// A node that goes away while it is being read is left out.
pub fn usb_nodes(present_only: bool) -> Result<Vec<DeviceNode>, PnpError> {
    let present = usb_device_ids(true)?;
    let ids = if present_only {
        present.clone()
    } else {
        usb_device_ids(false)?
    };
    Ok(ids
        .into_iter()
        .filter_map(|instance_id| {
            let is_present = lists_id(&present, &instance_id);
            read_node(instance_id, is_present).ok()
        })
        .collect())
}

/// Asks Windows to look for new hardware, as Device Manager's "Scan for
/// hardware changes" does, and waits until it is done.
pub fn scan_for_hardware_changes() -> Result<(), PnpError> {
    let mut root = 0;
    // SAFETY: `root` is a u32 to write the handle to, and outlives the call.
    // A null device ID asks for the root of the device tree.
    let code = unsafe { CM_Locate_DevNodeW(&mut root, ptr::null(), CM_LOCATE_DEVNODE_NORMAL) };
    check("CM_Locate_DevNodeW", code)?;
    // SAFETY: `root` is the handle CM_Locate_DevNodeW just returned.
    let code = unsafe { CM_Reenumerate_DevNode(root, CM_REENUMERATE_SYNCHRONOUS) };
    check("CM_Reenumerate_DevNode", code)
}

fn read_node(instance_id: String, present: bool) -> Result<DeviceNode, PnpError> {
    let node = locate(&instance_id, present)?;
    Ok(DeviceNode {
        present,
        hardware_ids: string_list_property(node, &DEVPKEY_Device_HardwareIds)?.unwrap_or_default(),
        location: string_property(node, &DEVPKEY_Device_LocationInfo)?,
        driver: Driver::from_service(string_property(node, &DEVPKEY_Device_Service)?.as_deref()),
        driver_inf: string_property(node, &DEVPKEY_Device_DriverInfPath)?,
        // Only a node that is plugged in has a status.
        problem: if present { problem(node)? } else { None },
        instance_id,
    })
}

fn check(call: &'static str, code: CONFIGRET) -> Result<(), PnpError> {
    if code == CR_SUCCESS {
        Ok(())
    } else {
        Err(PnpError::ConfigManager { call, code })
    }
}

/// The instance IDs of the USB devices: only those plugged in, or all.
fn usb_device_ids(present_only: bool) -> Result<Vec<String>, PnpError> {
    let enumerator = wide("USB");
    let mut flags = CM_GETIDLIST_FILTER_ENUMERATOR;
    if present_only {
        flags |= CM_GETIDLIST_FILTER_PRESENT;
    }
    for _ in 0..LIST_ATTEMPTS {
        let mut length = 0;
        // SAFETY: `length` is a u32 to write the size to, and `enumerator` is
        // a NUL-terminated UTF-16 string; both outlive the call.
        let code = unsafe { CM_Get_Device_ID_List_SizeW(&mut length, enumerator.as_ptr(), flags) };
        check("CM_Get_Device_ID_List_SizeW", code)?;
        let mut list = vec![0_u16; length as usize];
        // SAFETY: `list` has room for `length` UTF-16 units, the length
        // passed, and `enumerator` is as above; both outlive the call.
        let code = unsafe {
            CM_Get_Device_ID_ListW(enumerator.as_ptr(), list.as_mut_ptr(), length, flags)
        };
        if code != CR_BUFFER_SMALL {
            check("CM_Get_Device_ID_ListW", code)?;
            return Ok(string_list(&list));
        }
    }
    Err(PnpError::ConfigManager {
        call: "CM_Get_Device_ID_ListW",
        code: CR_BUFFER_SMALL,
    })
}

/// The device node handle for an instance ID. A node that is not plugged
/// in is found only as a phantom.
fn locate(instance_id: &str, present: bool) -> Result<u32, PnpError> {
    let id = wide(instance_id);
    let flags = if present {
        CM_LOCATE_DEVNODE_NORMAL
    } else {
        CM_LOCATE_DEVNODE_PHANTOM
    };
    let mut node = 0;
    // SAFETY: `node` is a u32 to write the handle to, and `id` is a
    // NUL-terminated UTF-16 string; both outlive the call.
    let code = unsafe { CM_Locate_DevNodeW(&mut node, id.as_ptr(), flags) };
    check("CM_Locate_DevNodeW", code).map(|()| node)
}

/// The node's problem code, if it has one.
fn problem(node: u32) -> Result<Option<u32>, PnpError> {
    let mut status = 0;
    let mut problem = 0;
    // SAFETY: `status` and `problem` are u32s to write to, and outlive the
    // call. A handle that went stale makes the call fail, nothing worse.
    let code = unsafe { CM_Get_DevNode_Status(&mut status, &mut problem, node, 0) };
    check("CM_Get_DevNode_Status", code)?;
    Ok((status & DN_HAS_PROBLEM != 0).then_some(problem))
}

fn string_property(node: u32, key: &DEVPROPKEY) -> Result<Option<String>, PnpError> {
    Ok(property(node, key)?
        .and_then(|(kind, value)| (kind == DEVPROP_TYPE_STRING).then(|| string_until_nul(&value))))
}

fn string_list_property(node: u32, key: &DEVPROPKEY) -> Result<Option<Vec<String>>, PnpError> {
    Ok(property(node, key)?
        .and_then(|(kind, value)| (kind == DEVPROP_TYPE_STRING_LIST).then(|| string_list(&value))))
}

/// A property's type and value, as UTF-16 units, or `None` if the node does
/// not have it.
fn property(node: u32, key: &DEVPROPKEY) -> Result<Option<(DEVPROPTYPE, Vec<u16>)>, PnpError> {
    let mut kind: DEVPROPTYPE = 0;
    let mut size = 0;
    // SAFETY: this asks for the size only, which a null buffer of size 0
    // allows. `key`, `kind` and `size` are valid for the call.
    let code =
        unsafe { CM_Get_DevNode_PropertyW(node, key, &mut kind, ptr::null_mut(), &mut size, 0) };
    match code {
        CR_BUFFER_SMALL => {}
        CR_NO_SUCH_VALUE => return Ok(None),
        CR_SUCCESS => return Ok(Some((kind, Vec::new()))),
        code => {
            return Err(PnpError::ConfigManager {
                call: "CM_Get_DevNode_PropertyW",
                code,
            });
        }
    }
    // UTF-16 units with room for `size` bytes.
    let mut value = vec![0_u16; (size as usize).div_ceil(2)];
    // SAFETY: `value` has room for at least `size` bytes, the size passed,
    // and is aligned for the UTF-16 strings that are read from it. `key`,
    // `kind` and `size` are valid for the call.
    let code = unsafe {
        CM_Get_DevNode_PropertyW(
            node,
            key,
            &mut kind,
            value.as_mut_ptr().cast(),
            &mut size,
            0,
        )
    };
    check("CM_Get_DevNode_PropertyW", code)?;
    Ok(Some((kind, value)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs on the Windows CI runner, which has USB host controllers and
    /// hubs, and on a developer's PC.
    #[test]
    fn lists_the_usb_devices_without_failing() {
        let present = usb_nodes(true).unwrap();
        assert!(present.iter().all(|node| node.present));
        assert!(
            present
                .iter()
                .all(|node| node.instance_id.starts_with("USB"))
        );
        let all = usb_nodes(false).unwrap();
        for node in &present {
            let same = all
                .iter()
                .find(|other| other.instance_id.eq_ignore_ascii_case(&node.instance_id));
            assert!(same.is_some_and(|other| other.present), "{node:?}");
        }
    }
}
