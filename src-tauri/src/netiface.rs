pub fn physical_adapter() -> Option<String> {
    #[cfg(windows)]
    {
        windows_physical_adapter()
    }
    #[cfg(not(windows))]
    {
        None
    }
}

#[cfg(windows)]
fn windows_physical_adapter() -> Option<String> {
    let mut size = 16_384u32;
    let mut buf = vec![0u8; size as usize];
    let flags = 0x0002 | 0x0004 | 0x0008 | 0x0080;
    let mut status = unsafe { GetAdaptersAddresses(0, flags, std::ptr::null_mut(), buf.as_mut_ptr(), &mut size) };
    if status == 111 {
        buf.resize(size as usize, 0);
        status = unsafe { GetAdaptersAddresses(0, flags, std::ptr::null_mut(), buf.as_mut_ptr(), &mut size) };
    }
    if status != 0 {
        return None;
    }
    let mut best: Option<(u8, String)> = None;
    let mut offset = 0usize;
    while offset + 108 <= buf.len() {
        let length = u32::from_le_bytes(buf[offset..offset + 4].try_into().ok()?) as usize;
        if length < 108 || offset + length > buf.len() {
            break;
        }
        let next = read_ptr(&buf, offset + 8);
        let friendly_ptr = read_ptr(&buf, offset + 72);
        let if_type = u32::from_le_bytes(buf[offset + 100..offset + 104].try_into().ok()?);
        let oper = i32::from_le_bytes(buf[offset + 104..offset + 108].try_into().ok()?);
        if oper == 1 {
            if let Some(name) = wide_ptr_to_string(friendly_ptr) {
                if let Some(rank) = adapter_rank(&name, if_type) {
                    if best.as_ref().map(|(current, _)| rank < *current).unwrap_or(true) {
                        best = Some((rank, name));
                    }
                }
            }
        }
        if next == 0 {
            break;
        }
        let base = buf.as_ptr() as usize;
        if next < base {
            break;
        }
        offset = next - base;
    }
    best.map(|(_, name)| name)
}

#[cfg(windows)]
fn adapter_rank(name: &str, if_type: u32) -> Option<u8> {
    let lower = name.to_ascii_lowercase();
    if lower.contains("wintun")
        || lower.contains("fluxtun")
        || lower.contains("loopback")
        || lower.contains("isatap")
        || lower.contains("teredo")
        || lower.contains("bluetooth")
        || lower.contains("virtual")
        || lower.contains("hyper-v")
        || lower.contains("vethernet")
        || lower.contains("vpn")
        || lower.contains("tap-")
        || lower.contains("pseudo")
    {
        return None;
    }
    match if_type {
        6 => Some(0),
        71 => Some(1),
        24 | 131 | 53 => None,
        _ => Some(4),
    }
}

#[cfg(windows)]
fn read_ptr(buf: &[u8], offset: usize) -> usize {
    if offset + 8 > buf.len() {
        return 0;
    }
    usize::from_le_bytes(buf[offset..offset + 8].try_into().unwrap_or([0; 8]))
}

#[cfg(windows)]
fn wide_ptr_to_string(ptr: usize) -> Option<String> {
    if ptr == 0 {
        return None;
    }
    let mut units = Vec::new();
    unsafe {
        let mut cursor = ptr as *const u16;
        for _ in 0..256 {
            let value = *cursor;
            if value == 0 {
                break;
            }
            units.push(value);
            cursor = cursor.add(1);
        }
    }
    let name = String::from_utf16_lossy(&units).trim().to_string();
    if name.is_empty() {
        None
    } else {
        Some(name)
    }
}

#[cfg(windows)]
#[link(name = "iphlpapi")]
extern "system" {
    fn GetAdaptersAddresses(
        family: u32,
        flags: u32,
        reserved: *mut std::ffi::c_void,
        addresses: *mut u8,
        size: *mut u32,
    ) -> u32;
}

#[cfg(test)]
mod tests {
    use super::physical_adapter;

    #[test]
    fn physical_adapter_skips_virtual_names() {
        if let Some(name) = physical_adapter() {
            let lower = name.to_ascii_lowercase();
            assert!(!lower.contains("wintun"));
            assert!(!lower.contains("fluxtun"));
            assert!(!lower.contains("loopback"));
        }
    }
}
