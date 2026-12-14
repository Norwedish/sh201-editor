//! The Configuration Manager calls (`cfgmgr32.dll`). This module holds the
//! only unsafe code in the workspace. Each unsafe block makes one call, with
//! pointers to memory that this function owns and that outlives the call.

use std::ptr;

use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_GETIDLIST_FILTER_ENUMERATOR, CM_GETIDLIST_FILTER_PRESENT, CM_Get_DevNode_PropertyW,
    CM_Get_DevNode_Status, CM_Get_Device_ID_List_SizeW, CM_Get_Device_ID_ListW,
    CM_LOCATE_DEVNODE_NORMAL, CM_Locate_DevNodeW, CONFIGRET, CR_BUFFER_SMALL, CR_NO_SUCH_VALUE,
    CR_SUCCESS, DN_HAS_PROBLEM,
};
use windows_sys::Win32::Devices::Properties::{
    DEVPKEY_Device_LocationInfo, DEVPKEY_Device_Service, DEVPROP_TYPE_STRING, DEVPROPTYPE,
};
use windows_sys::Win32::Foundation::DEVPROPKEY;

use crate::node::{DeviceNode, Driver, PnpError, is_sh201, string_list, string_until_nul};

/// Tries at reading the device ID list, which can grow between asking for
/// its size and reading it.
const LIST_ATTEMPTS: usize = 3;

/// The SH-201 device nodes that are plugged in, with or without a driver.
pub fn present_sh201_nodes() -> Result<Vec<DeviceNode>, PnpError> {
    let mut nodes = present_usb_nodes()?;
    nodes.retain(|node| is_sh201(&node.instance_id));
    Ok(nodes)
}

/// Every USB device node that is plugged in, for diagnostics. A node that
/// goes away while it is being read is left out.
pub fn present_usb_nodes() -> Result<Vec<DeviceNode>, PnpError> {
    Ok(present_usb_device_ids()?
        .into_iter()
        .filter_map(|instance_id| read_node(instance_id).ok())
        .collect())
}

fn read_node(instance_id: String) -> Result<DeviceNode, PnpError> {
    let node = locate(&instance_id)?;
    Ok(DeviceNode {
        location: string_property(node, &DEVPKEY_Device_LocationInfo)?,
        driver: Driver::from_service(string_property(node, &DEVPKEY_Device_Service)?.as_deref()),
        problem: problem(node)?,
        instance_id,
    })
}

/// A NUL-terminated UTF-16 copy of `text`, for the W functions.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

fn check(call: &'static str, code: CONFIGRET) -> Result<(), PnpError> {
    if code == CR_SUCCESS {
        Ok(())
    } else {
        Err(PnpError { call, code })
    }
}

/// The instance IDs of the USB devices that are plugged in.
fn present_usb_device_ids() -> Result<Vec<String>, PnpError> {
    let enumerator = wide("USB");
    let flags = CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT;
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
    Err(PnpError {
        call: "CM_Get_Device_ID_ListW",
        code: CR_BUFFER_SMALL,
    })
}

/// The device node handle for an instance ID.
fn locate(instance_id: &str) -> Result<u32, PnpError> {
    let id = wide(instance_id);
    let mut node = 0;
    // SAFETY: `node` is a u32 to write the handle to, and `id` is a
    // NUL-terminated UTF-16 string; both outlive the call.
    let code = unsafe { CM_Locate_DevNodeW(&mut node, id.as_ptr(), CM_LOCATE_DEVNODE_NORMAL) };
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

/// A string property of the node, or `None` if the node does not have it.
fn string_property(node: u32, key: &DEVPROPKEY) -> Result<Option<String>, PnpError> {
    let mut kind: DEVPROPTYPE = 0;
    let mut size = 0;
    // SAFETY: this asks for the size only, which a null buffer of size 0
    // allows. `key`, `kind` and `size` are valid for the call.
    let code =
        unsafe { CM_Get_DevNode_PropertyW(node, key, &mut kind, ptr::null_mut(), &mut size, 0) };
    match code {
        CR_BUFFER_SMALL => {}
        CR_NO_SUCH_VALUE => return Ok(None),
        // An empty property.
        CR_SUCCESS => return Ok(None),
        code => {
            return Err(PnpError {
                call: "CM_Get_DevNode_PropertyW",
                code,
            });
        }
    }
    // UTF-16 units with room for `size` bytes.
    let mut value = vec![0_u16; (size as usize).div_ceil(2)];
    // SAFETY: `value` has room for at least `size` bytes, the size passed,
    // and is aligned for the UTF-16 string the property holds. `key`, `kind`
    // and `size` are valid for the call.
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
    Ok((kind == DEVPROP_TYPE_STRING).then(|| string_until_nul(&value)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs on the Windows CI runner, which has USB host controllers and
    /// hubs but no SH-201.
    #[test]
    fn lists_the_usb_devices_without_failing() {
        let nodes = present_usb_nodes().unwrap();
        assert!(nodes.iter().all(|node| node.instance_id.starts_with("USB")));
        assert!(
            present_sh201_nodes()
                .unwrap()
                .iter()
                .all(|node| is_sh201(&node.instance_id))
        );
    }
}
