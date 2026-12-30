use super::adb::{
    normalize_wifi_endpoint, parse_adb_devices, parse_adb_mdns_services, parse_android_wifi_ip,
};
use super::scrcpy::build_scrcpy_args;
use super::{AdbDeviceState, MirrorOptions, TransportKind};

#[test]
fn parses_usb_wifi_mdns_and_states_from_adb_devices() {
    let sample = "\
* daemon not running; starting now at tcp:5037
* daemon started successfully
List of devices attached
R5CT12345AB\tdevice product:dm1q model:SM_S911B device:dm1q transport_id:1
192.168.1.50:5555\tdevice product:panther model:Pixel_7 device:panther transport_id:2
adb-R5CT12345AB-xyz._adb-tls-connect._tcp\tunauthorized transport_id:3
192.168.1.80:5555\toffline transport_id:4
";
    let parsed = parse_adb_devices(sample);
    assert_eq!(parsed.len(), 4);

    assert_eq!(parsed[0].serial, "R5CT12345AB");
    assert_eq!(parsed[0].transport, TransportKind::Usb);
    assert_eq!(parsed[0].state, AdbDeviceState::Device);
    assert_eq!(parsed[0].display_name(), "SM S911B");
    assert!(parsed[0].is_ready());

    assert_eq!(parsed[1].serial, "192.168.1.50:5555");
    assert_eq!(parsed[1].transport, TransportKind::Wifi);
    assert_eq!(parsed[1].state, AdbDeviceState::Device);
    assert_eq!(parsed[1].display_name(), "Pixel 7");

    assert_eq!(parsed[2].transport, TransportKind::Wifi);
    assert_eq!(parsed[2].state, AdbDeviceState::Unauthorized);
    assert!(!parsed[2].is_ready());

    assert_eq!(parsed[3].transport, TransportKind::Wifi);
    assert_eq!(parsed[3].state, AdbDeviceState::Offline);
    assert!(!parsed[3].is_ready());
}

#[test]
fn extracts_android_wifi_ip_with_route_and_addr_fallback() {
    let route = "192.168.1.0/24 dev wlan0 proto kernel scope link src 192.168.1.42\n";
    assert_eq!(
        parse_android_wifi_ip(route, "").as_deref(),
        Some("192.168.1.42")
    );

    let loopback_route = "127.0.0.0/8 dev lo scope link src 127.0.0.1\n";
    let addr = "23: wlan0: <BROADCAST,MULTICAST,UP>\n    inet 10.0.0.25/24 brd 10.0.0.255 scope global wlan0\n";
    assert_eq!(
        parse_android_wifi_ip(loopback_route, addr).as_deref(),
        Some("10.0.0.25")
    );
}

#[test]
fn normalizes_and_validates_wifi_endpoints() {
    assert_eq!(
        normalize_wifi_endpoint("192.168.1.50", 5555).unwrap(),
        "192.168.1.50:5555"
    );
    assert_eq!(
        normalize_wifi_endpoint("http://192.168.1.50:5556/", 5555).unwrap(),
        "192.168.1.50:5556"
    );
    assert!(normalize_wifi_endpoint("", 5555).is_err());
    assert!(normalize_wifi_endpoint("192.168.1.50:abc", 5555).is_err());
    assert!(normalize_wifi_endpoint("192.168.1.50:0", 5555).is_err());
    assert!(normalize_wifi_endpoint("192.168.1.50 5555", 5555).is_err());

    let mdns = "\
List of discovered mdns services
adb-ZY22MNRV4G-nV7DK3\t_adb-tls-connect._tcp.\t192.168.1.103:39123
adb-ZY22MNRV4G-nV7DK3\t_adb-tls-pairing._tcp.\t192.168.1.103:41234
";
    assert_eq!(
        parse_adb_mdns_services(mdns),
        vec!["192.168.1.103:39123".to_string()]
    );
}

#[test]
fn builds_scrcpy_args_for_defaults_and_custom_flags() {
    let default_args = build_scrcpy_args("R5CT12345AB", "Pixel 7", &MirrorOptions::default());
    assert!(default_args.windows(2).any(|w| w == ["--serial", "R5CT12345AB"]));
    assert!(default_args.windows(2).any(|w| w == ["--window-title", "Synapse · Pixel 7"]));
    assert!(default_args.windows(2).any(|w| w == ["--max-size", "1600"]));
    assert!(default_args.windows(2).any(|w| w == ["--max-fps", "60"]));
    assert!(default_args.windows(2).any(|w| w == ["--video-bit-rate", "12M"]));
    assert!(default_args.contains(&"--stay-awake".to_string()));
    assert!(!default_args.contains(&"--no-audio".to_string()));

    let custom = MirrorOptions {
        max_size: 0,
        max_fps: 0,
        bit_rate_mbps: 20,
        audio: false,
        turn_screen_off: true,
        stay_awake: false,
        always_on_top: true,
        read_only: true,
    };
    let custom_args = build_scrcpy_args("192.168.1.50:5555", "Mi teléfono", &custom);
    assert!(!custom_args.contains(&"--max-size".to_string()));
    assert!(!custom_args.contains(&"--max-fps".to_string()));
    assert!(custom_args.windows(2).any(|w| w == ["--video-bit-rate", "20M"]));
    assert!(custom_args.contains(&"--no-audio".to_string()));
    assert!(custom_args.contains(&"--turn-screen-off".to_string()));
    assert!(!custom_args.contains(&"--stay-awake".to_string()));
    assert!(custom_args.contains(&"--always-on-top".to_string()));
    assert!(custom_args.contains(&"--no-control".to_string()));
}

#[test]
fn encodes_stream_header_and_detects_virtual_idd_adapters() {
    use super::host::{
        ClientDisplaySpec, DisplayTarget, HostStreamOptions, MOD_CTRL, RemoteInputEvent,
        build_ffmpeg_capture_args, effective_max_width, encode_stream_header,
        is_virtual_idd_adapter, read_remote_input_event, scaled_even_dimensions,
    };

    let header = encode_stream_header(2560, 1152);
    assert_eq!(&header[0..4], b"SYNS");
    assert_eq!(u16::from_be_bytes([header[4], header[5]]), 1);
    assert_eq!(
        u32::from_be_bytes([header[8], header[9], header[10], header[11]]),
        2560
    );
    assert_eq!(
        u32::from_be_bytes([header[12], header[13], header[14], header[15]]),
        1152
    );

    assert!(is_virtual_idd_adapter("Indirect Display Driver (IddSampleDriver)"));
    assert!(is_virtual_idd_adapter("Lenovo Graphics Adapter"));
    assert!(!is_virtual_idd_adapter("NVIDIA GeForce RTX 4060"));

    let display = DisplayTarget {
        index: 0,
        name: "DISPLAY7".into(),
        device_string: "Lenovo Graphics Adapter".into(),
        left: 0,
        top: 0,
        logical_width: 2048,
        logical_height: 922,
        width: 2560,
        height: 1152,
        is_primary: true,
        is_virtual_idd: true,
    };
    assert_eq!(scaled_even_dimensions(&display, 1280), (1280, 576));
    assert_eq!(scaled_even_dimensions(&display, 0), (2560, 1152));

    let phone_spec = ClientDisplaySpec {
        max_edge: 2712,
        min_edge: 1220,
        refresh_fps: 90,
    };
    // Como 2560 <= 2712 del teléfono, conserva resolución física nativa 1:1 (0 = sin reescalar).
    assert_eq!(effective_max_width(&display, 0, Some(phone_spec)), 0);

    let hw_args = build_ffmpeg_capture_args(&display, &HostStreamOptions::default(), "h264_mf_hw");
    assert!(hw_args
        .iter()
        .any(|a| a.contains("ddagrab=output_idx=0:framerate=60") && a.contains("scale_d3d11=format=nv12")));
    assert!(hw_args.windows(2).any(|w| w == ["-hw_encoding", "1"]));
    assert!(hw_args.windows(2).any(|w| w == ["-rate_control", "ld_vbr"]));
    assert!(hw_args.windows(2).any(|w| w == ["-quality", "0"]));
    assert!(hw_args.windows(2).any(|w| w == ["-flush_packets", "1"]));

    let mut frame_buf = Vec::new();
    let text = "Hola ñ";
    frame_buf.extend_from_slice(b"SYNI");
    frame_buf.push(1);
    frame_buf.extend_from_slice(&(text.len() as u16).to_be_bytes());
    frame_buf.extend_from_slice(text.as_bytes());
    frame_buf.extend_from_slice(b"SYNI");
    frame_buf.push(2);
    frame_buf.push(MOD_CTRL);
    frame_buf.extend_from_slice(&0x0056u16.to_be_bytes());

    let mut cursor = std::io::Cursor::new(frame_buf);
    assert_eq!(
        read_remote_input_event(&mut cursor).unwrap(),
        Some(RemoteInputEvent::Text("Hola ñ".into()))
    );
    assert_eq!(
        read_remote_input_event(&mut cursor).unwrap(),
        Some(RemoteInputEvent::VirtualKey {
            modifiers: MOD_CTRL,
            vk: 0x56
        })
    );
    assert_eq!(read_remote_input_event(&mut cursor).unwrap(), None);

    let scaled_opts = HostStreamOptions {
        max_width: 1920,
        ..HostStreamOptions::default()
    };
    let sw_args = build_ffmpeg_capture_args(&display, &scaled_opts, "libopenh264");
    assert!(sw_args.iter().any(|a| a.contains("scale=1920:-2:flags=lanczos")));
    assert!(sw_args.windows(2).any(|w| w == ["-c:v", "libopenh264"]));

    use super::mic::{
        AudioOutputDevice, is_virtual_audio_cable, parse_mic_hello, pick_preferred_output_device,
    };
    let mic_payload: [u8; 8] = [0x00, 0x00, 0xBB, 0x80, 0x00, 0x01, 0x00, 0x10]; // 48000 Hz, mono, 16-bit
    let fmt = parse_mic_hello(&mic_payload).unwrap();
    assert_eq!(fmt.sample_rate, 48000);
    assert_eq!(fmt.channels, 1);
    assert_eq!(fmt.bits_per_sample, 16);
    assert!(parse_mic_hello(&[0; 8]).is_none());

    assert!(is_virtual_audio_cable("Altavoces (MIXLINE)"));
    assert!(is_virtual_audio_cable("Synapse (Virtual Audio)"));
    assert!(is_virtual_audio_cable("Line (Voicemod Virtual Audio Device)"));
    assert!(is_virtual_audio_cable("CABLE Input (VB-Audio Virtual Cable)"));
    assert!(!is_virtual_audio_cable("Speakers (Realtek(R) Audio)"));

    let outputs = vec![
        AudioOutputDevice {
            id: 0,
            name: "Speakers (Realtek(R) Audio)".into(),
            is_virtual_cable: false,
        },
        AudioOutputDevice {
            id: 1,
            name: "Altavoces (MIXLINE)".into(),
            is_virtual_cable: true,
        },
        AudioOutputDevice {
            id: 2,
            name: "Line (Voicemod Virtual Audio De".into(),
            is_virtual_cable: true,
        },
    ];
    assert_eq!(
        pick_preferred_output_device(&outputs, None).unwrap().name,
        "Line (Voicemod Virtual Audio De"
    );
    assert_eq!(
        pick_preferred_output_device(&outputs, Some("Realtek")).unwrap().name,
        "Speakers (Realtek(R) Audio)"
    );
}

#[cfg(windows)]
#[test]
fn uia_focus_detector_initializes_and_queries_safely() {
    let _ = super::host::probe_text_input_focus_for_test();
}

#[cfg(windows)]
#[test]
fn wasapi_loopback_opens_default_render_endpoint() {
    super::mic::probe_wasapi_loopback_for_test()
        .expect("WASAPI Loopback debería abrir el endpoint de salida predeterminado");
}

#[test]
fn decodes_multitouch_input_frame() {
    use super::host::{RemoteInputEvent, RemoteTouchContact, read_remote_input_event};

    let mut raw = Vec::new();
    raw.extend_from_slice(b"SYNI");
    raw.push(4);
    raw.push(2);
    // Dedo 0: DOWN en (32768, 16384)
    raw.push(0);
    raw.push(1);
    raw.extend_from_slice(&32768u16.to_be_bytes());
    raw.extend_from_slice(&16384u16.to_be_bytes());
    // Dedo 1: UPDATE en (40000, 20000)
    raw.push(1);
    raw.push(2);
    raw.extend_from_slice(&40000u16.to_be_bytes());
    raw.extend_from_slice(&20000u16.to_be_bytes());

    let mut cursor = std::io::Cursor::new(raw);
    assert_eq!(
        read_remote_input_event(&mut cursor).unwrap(),
        Some(RemoteInputEvent::TouchFrame(vec![
            RemoteTouchContact {
                id: 0,
                action: 1,
                x_norm: 32768,
                y_norm: 16384,
            },
            RemoteTouchContact {
                id: 1,
                action: 2,
                x_norm: 40000,
                y_norm: 20000,
            },
        ]))
    );
}

#[cfg(windows)]
#[test]
fn touch_injection_initializes_with_expected_abi_size() {
    let (ok, struct_size) = super::host::probe_touch_injection_for_test();
    assert_eq!(struct_size, 144, "POINTER_TOUCH_INFO x64 debe medir 144 bytes");
    assert!(ok, "InitializeTouchInjection debería inicializarse en Windows");
}

#[test]
fn matches_paired_capture_endpoint_for_virtual_audio_cables() {
    use super::mic::find_paired_capture_endpoint;

    let captures = vec![
        (
            "{0.0.1.00000000}.{dm30}".to_string(),
            "Microphone (DM30 USB Microphone)".to_string(),
        ),
        (
            "{0.0.1.00000000}.{voicemod}".to_string(),
            "Microphone (Voicemod Virtual Audio Device (WDM))".to_string(),
        ),
        (
            "{0.0.1.00000000}.{mixline}".to_string(),
            "Microphone (MIXLINE Stream)".to_string(),
        ),
        (
            "{0.0.1.00000000}.{synapse}".to_string(),
            "Synapse Microphone (VB-Audio Virtual Cable)".to_string(),
        ),
    ];

    // Nombre truncado a 31 caracteres tal como lo entrega winmm::WaveOutCapsW.
    assert_eq!(
        find_paired_capture_endpoint("Line (Voicemod Virtual Audio De", &captures)
            .map(|(id, _)| id.as_str()),
        Some("{0.0.1.00000000}.{voicemod}")
    );
    assert_eq!(
        find_paired_capture_endpoint("Synapse (VB-Audio Virtual Cable", &captures)
            .map(|(id, _)| id.as_str()),
        Some("{0.0.1.00000000}.{synapse}")
    );
    assert_eq!(
        find_paired_capture_endpoint("Altavoces (MIXLINE)", &captures).map(|(id, _)| id.as_str()),
        Some("{0.0.1.00000000}.{mixline}")
    );
    // Nunca debe cambiar el micrófono por defecto si la salida elegida es un altavoz físico.
    assert!(find_paired_capture_endpoint("Speakers (Realtek(R) Audio)", &captures).is_none());
}

#[cfg(windows)]
#[test]
fn default_capture_policy_enumerates_and_roundtrips_safely() {
    let (count, current_id) = super::mic::probe_default_capture_policy_for_test()
        .expect("IPolicyConfig debería enumerar y aplicar el endpoint de captura actual");
    assert!(count >= 1);
    assert!(!current_id.is_empty());
}

#[test]
fn builds_raw_gdi_pipe_ffmpeg_args_with_optional_scaling() {
    use super::host::{HostStreamOptions, bgra_to_nv12, build_ffmpeg_raw_pipe_args};

    let opts = HostStreamOptions::default();
    let same = build_ffmpeg_raw_pipe_args(2560, 1152, 2560, 1152, &opts, "h264_mf_hw");
    assert!(same.windows(2).any(|w| w == ["-f", "rawvideo"]));
    assert!(same.windows(2).any(|w| w == ["-pix_fmt", "nv12"]));
    assert!(same.windows(2).any(|w| w == ["-probesize", "32"]));
    assert!(same.windows(2).any(|w| w == ["-analyzeduration", "0"]));
    assert!(same.windows(2).any(|w| w == ["-thread_queue_size", "1"]));
    assert!(same.windows(2).any(|w| w == ["-video_size", "2560x1152"]));
    assert!(same.windows(2).any(|w| w == ["-framerate", "60"]));
    assert!(!same.iter().any(|a| a == "-vf"));
    assert!(same.windows(2).any(|w| w == ["-hw_encoding", "1"]));
    assert!(same.windows(2).any(|w| w == ["-rate_control", "ld_vbr"]));
    assert!(same
        .windows(2)
        .any(|w| w == ["-bsf:v", "filter_units=remove_types=6|12"]));

    let scaled = build_ffmpeg_raw_pipe_args(2048, 922, 2560, 1152, &opts, "h264_mf_hw");
    assert!(scaled
        .windows(2)
        .any(|w| w == ["-vf", "scale=2560:1152:flags=fast_bilinear"]));

    // Verificar conversión BGRA -> NV12 (blanco puro 2x2 => Y=235, U=128, V=128)
    let white_2x2 = vec![255u8; 2 * 2 * 4];
    let mut nv12 = Vec::new();
    bgra_to_nv12(&white_2x2, 2, 2, &mut nv12);
    assert_eq!(nv12.len(), 6);
    assert_eq!(&nv12[0..4], &[235, 235, 235, 235]);
    assert_eq!(&nv12[4..6], &[128, 128]);
}

#[cfg(windows)]
#[test]
fn gdi_screen_capturer_reads_live_bgra_frame() {
    let (w, h, len) = super::host::probe_gdi_capture_for_test()
        .expect("GDI BitBlt debería capturar un fotograma válido de la pantalla activa");
    assert_eq!(len, (w as usize) * (h as usize) * 4);
}

#[test]
fn picks_phone_native_or_best_aspect_mode_and_updates_vdd_xml() {
    use super::host::{
        ClientDisplaySpec, ensure_vdd_xml_has_resolution, pick_best_display_mode,
    };

    let modes = vec![
        (640, 480, 60),
        (1920, 1080, 60),
        (2400, 1080, 60),
        (2560, 1152, 60),
        (2560, 1152, 90),
        (2712, 1220, 60),
        (2712, 1220, 90),
    ];
    let moto = ClientDisplaySpec {
        max_edge: 2712,
        min_edge: 1220,
        refresh_fps: 120,
    };
    assert_eq!(pick_best_display_mode(&modes, moto), Some((2712, 1220, 90)));

    // Si no está exacta la nativa, elige 2560x1152 (mismo aspecto 20:9, <= nativa) y nunca 640x480.
    let without_exact: Vec<_> = modes
        .iter()
        .copied()
        .filter(|&(w, h, _)| !(w == 2712 && h == 1220))
        .collect();
    assert_eq!(
        pick_best_display_mode(&without_exact, moto),
        Some((2560, 1152, 90))
    );

    let xml = "<vdd_settings>\n    <resolutions>\n        <resolution>\n            <width>1920</width>\n            <height>1080</height>\n            <refresh_rate>60</refresh_rate>\n        </resolution>\n    </resolutions>\n</vdd_settings>";
    assert!(ensure_vdd_xml_has_resolution(xml, 1920, 1080).is_none());
    let updated = ensure_vdd_xml_has_resolution(xml, 2712, 1220).unwrap();
    assert!(updated.contains("<width>2712</width>"));
    assert!(updated.contains("<height>1220</height>"));
    assert!(ensure_vdd_xml_has_resolution(&updated, 2712, 1220).is_none());
}

#[test]
fn clipboard_sync_framing_digest_echo_guard_and_dib_roundtrip() {
    use super::clipboard::{
        EchoGuard, KIND_HEARTBEAT, KIND_IMAGE, KIND_TEXT, MAX_TEXT_BYTES, compute_digest,
        dib_to_rgba, encode_packet, parse_clipboard_hello, read_packet, rgba_to_dib,
    };

    assert!(parse_clipboard_hello(&[0x00, 0x01, 0x00, 0x00]));
    assert!(!parse_clipboard_hello(&[0x00, 0x02, 0x00, 0x00]));

    let text_wire = encode_packet(KIND_TEXT, "Hola Synapse\nLínea 2".as_bytes()).unwrap();
    let img_wire = encode_packet(KIND_IMAGE, &[0x89, b'P', b'N', b'G', 1, 2, 3, 4]).unwrap();
    let hb_wire = encode_packet(KIND_HEARTBEAT, &[]).unwrap();

    let mut stream_bytes = Vec::new();
    stream_bytes.extend_from_slice(&text_wire);
    stream_bytes.extend_from_slice(&img_wire);
    stream_bytes.extend_from_slice(&hb_wire);

    let mut cursor = std::io::Cursor::new(stream_bytes);
    let p1 = read_packet(&mut cursor).unwrap().unwrap();
    assert_eq!(p1.kind, KIND_TEXT);
    assert_eq!(p1.payload, "Hola Synapse\nLínea 2".as_bytes());
    let p2 = read_packet(&mut cursor).unwrap().unwrap();
    assert_eq!(p2.kind, KIND_IMAGE);
    assert_eq!(p2.payload, vec![0x89, b'P', b'N', b'G', 1, 2, 3, 4]);
    let p3 = read_packet(&mut cursor).unwrap().unwrap();
    assert_eq!(p3.kind, KIND_HEARTBEAT);
    assert!(p3.payload.is_empty());
    assert!(read_packet(&mut cursor).unwrap().is_none());

    // Límite de texto protegido.
    assert!(encode_packet(KIND_TEXT, &vec![b'a'; MAX_TEXT_BYTES + 1]).is_err());

    // Normalización CRLF -> LF garantiza hashes idénticos Windows ↔ Android.
    let d_crlf = compute_digest(KIND_TEXT, b"Linea 1\r\nLinea 2");
    let d_lf = compute_digest(KIND_TEXT, b"Linea 1\nLinea 2");
    assert_eq!(d_crlf, d_lf);
    assert_ne!(d_lf, compute_digest(KIND_IMAGE, b"Linea 1\nLinea 2"));

    // Anti-eco por secuencia + hash.
    let mut guard = EchoGuard::default();
    assert!(guard.should_apply_remote(d_lf));
    guard.record_remote_applied(d_lf, Some(42));
    assert!(guard.is_sequence_suppressed(42));
    assert!(!guard.is_sequence_suppressed(43));
    assert!(!guard.should_send_local(d_lf));
    assert!(!guard.should_apply_remote(d_lf));

    let d_pc = compute_digest(KIND_TEXT, b"Nuevo en PC");
    assert!(guard.should_send_local(d_pc));
    assert!(!guard.should_send_local(d_pc));

    // Roundtrip RGBA <-> CF_DIB (2x2 con colores distintos por cuadrante).
    let rgba = vec![
        255, 0, 0, 255, // (0,0) rojo
        0, 255, 0, 255, // (1,0) verde
        0, 0, 255, 255, // (0,1) azul
        255, 255, 0, 255, // (1,1) amarillo
    ];
    let dib = rgba_to_dib(2, 2, &rgba).unwrap();
    let (w, h, back) = dib_to_rgba(&dib).unwrap();
    assert_eq!((w, h), (2, 2));
    assert_eq!(back, rgba);
}

#[test]
fn webcam_protocol_parses_hello_frame_headers_and_orients_frames() {
    use super::webcam::{
        CODEC_MJPEG, FLAG_KEYFRAME, FLAG_MIRROR, MAX_FRAME_BYTES, build_preview_bgra, orient_frame,
        parse_frame_header, parse_webcam_hello,
    };

    // SYNV payload: MJPEG, frontal, 1280x720, 30 fps
    let payload: [u8; 8] = [CODEC_MJPEG, 1, 0x05, 0x00, 0x02, 0xD0, 0x00, 0x1E];
    let hello = parse_webcam_hello(&payload).unwrap();
    assert_eq!(hello.codec, CODEC_MJPEG);
    assert!(hello.facing_front);
    assert_eq!(hello.width, 1280);
    assert_eq!(hello.height, 720);
    assert_eq!(hello.fps, 30);
    assert!(parse_webcam_hello(&[99, 0, 0x05, 0x00, 0x02, 0xD0, 0x00, 0x1E]).is_none());

    let mut hdr_bytes = [0u8; 8];
    hdr_bytes[0..4].copy_from_slice(&20480u32.to_be_bytes());
    hdr_bytes[4..6].copy_from_slice(&90u16.to_be_bytes());
    hdr_bytes[6..8].copy_from_slice(&(FLAG_MIRROR | FLAG_KEYFRAME).to_be_bytes());
    let hdr = parse_frame_header(&hdr_bytes).unwrap();
    assert_eq!(hdr.payload_len, 20480);
    assert_eq!(hdr.rotation_deg, 90);
    assert_eq!(hdr.flags, FLAG_MIRROR | FLAG_KEYFRAME);

    let mut bad_hdr = [0u8; 8];
    bad_hdr[0..4].copy_from_slice(&((MAX_FRAME_BYTES as u32) + 1).to_be_bytes());
    assert!(parse_frame_header(&bad_hdr).is_err());

    // Imagen 4x2 rotada 90° -> 2x4 y canal BGRA para GPUI.
    let mut img = image::RgbaImage::new(4, 2);
    img.put_pixel(0, 0, image::Rgba([255, 10, 20, 255]));
    let oriented = orient_frame(img, 90, false);
    assert_eq!(oriented.dimensions(), (2, 4));
    let (pw, ph, bgra) = build_preview_bgra(&oriented, 640);
    assert_eq!((pw, ph), (2, 4));
    assert_eq!(bgra.len(), 2 * 4 * 4);
    // El píxel (0,0) tras rotar 90° CW está en (1,0): R=255, G=10, B=20 -> BGRA = [20, 10, 255, 255].
    let offset = 1 * 4;
    assert_eq!(&bgra[offset..offset + 4], &[20, 10, 255, 255]);
}

#[cfg(windows)]
#[test]
fn probes_windows_virtual_camera_backend_safely() {
    let _ = super::webcam::detect_virtual_camera_backend();
    let _ = super::webcam::probe_mf_virtual_camera_api_for_test();
}
