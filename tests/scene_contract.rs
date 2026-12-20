use keylab61_lab::display::{Framebuffer, PanelTransfer, Scene, decode_frame};

#[test]
fn pixels_are_vertical_bits_inside_each_page() {
    assert_eq!(Framebuffer::locate_pixel(127, 63), Some((1023, 7)));
    assert_eq!(Framebuffer::locate_pixel(59, 22), Some((315, 6)));
    assert_eq!(Framebuffer::locate_pixel(0, 64), None);
}

#[test]
fn invalid_layers_are_rejected_before_emulation() {
    for layer in [
        r#"{"draw":"pixel","x":128,"y":0,"lit":true}"#,
        r#"{"draw":"clear","lit":false,"typo":true}"#,
        r#"{"draw":"rectangle","x":1,"y":1,"width":65535,"height":3}"#,
        r#"{"draw":"text","x":0,"y":0,"font":"large","text":"\u00f1"}"#,
    ] {
        assert!(Scene::parse(&format!(r#"{{"layers":[{layer}]}}"#)).is_err());
    }
}

#[test]
fn page_decoder_checks_order_length_and_payload() {
    let mut bus = Vec::new();
    for page in 0..8 {
        bus.push(PanelTransfer::Command(vec![0xB0 + page]));
        bus.push(PanelTransfer::Command(vec![0x10, 4]));
        bus.push(PanelTransfer::Data(vec![page; 128]));
    }
    assert_eq!(decode_frame(&bus).unwrap().bytes()[1023], 7);
    assert!(decode_frame(&bus[..23]).is_err());
    bus.swap(0, 3);
    assert!(decode_frame(&bus).is_err());
    bus.swap(0, 3);
    bus[2] = PanelTransfer::Data(vec![0; 127]);
    assert!(decode_frame(&bus).is_err());
}
