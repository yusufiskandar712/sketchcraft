//! The icon of the program file in Windows Explorer: a resource table of the PE format, as assembler data.
//! The usual way needs a resource compiler, which Rust for GNU does not bring along.
//! The number of each picture is its side in pixels. The numbers have to go up.

std::arch::global_asm!(
    r#"
    .section .rsrc$01,"dr"
    .macro icon_folder entries
        .long 0, 0, 0
        .short 0, \entries
    .endm
    .macro icon_entry number, folder
        .long \number, 0x80000000 + \folder - icon_root
    .endm
    .macro icon_file name
        icon_folder 1
        .long 0, 1f - icon_root
        1: .rva icon_start_\name
        .long icon_end_\name - icon_start_\name, 0, 0
    .endm

    icon_root:
        icon_folder 2
        icon_entry 3, icon_pictures
        icon_entry 14, icon_groups
    icon_pictures:
        icon_folder 6
        .irp n, 16, 24, 32, 48, 96, 256
            icon_entry \n, icon_picture_\n
        .endr
    icon_groups:
        icon_folder 1
        icon_entry 1, icon_group
    icon_group:
        icon_file list
    .irp n, 16, 24, 32, 48, 96, 256
    icon_picture_\n:
        icon_file \n
    .endr

    icon_start_list:
        .short 0, 1, 6
        .irp n, 16, 24, 32, 48, 96, 256
            .byte \n & 255, \n & 255, 0, 0
            .short 1, 32
            .long icon_end_\n - icon_start_\n
            .short \n
        .endr
    icon_end_list:
    .irp n, 16, 24, 32, 48, 96, 256
        .balign 4
    icon_start_\n:
        .incbin "crates/app/icon/\n\().png"
    icon_end_\n:
    .endr
    .text
    "#
);

#[cfg(test)]
mod tests {
    use std::ffi::c_void;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn FindResourceW(module: *const c_void, name: usize, kind: usize) -> *const c_void;
        fn SizeofResource(module: *const c_void, resource: *const c_void) -> u32;
        fn LoadResource(module: *const c_void, resource: *const c_void) -> *const u8;
    }

    #[test]
    fn windows_finds_every_size_of_the_icon() {
        let read = |name, kind| unsafe {
            let none = std::ptr::null();
            let found = FindResourceW(none, name, kind);
            assert!(!found.is_null(), "{name} of kind {kind}");
            std::slice::from_raw_parts(LoadResource(none, found), SizeofResource(none, found) as usize)
        };
        let list = read(1, 14);
        assert_eq!(list.len(), 6 + 6 * 14);
        for entry in list[6..].chunks(14) {
            let side = u16::from_le_bytes([entry[12], entry[13]]) as usize;
            let png = read(side, 3);
            assert_eq!(png.len() as u32, u32::from_le_bytes(entry[8..12].try_into().unwrap()));
            assert_eq!(eframe::icon_data::from_png_bytes(png).unwrap().width as usize, side);
        }
    }
}
