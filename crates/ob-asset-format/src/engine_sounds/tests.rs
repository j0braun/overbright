use super::*;

/// A GIN of `frames` samples: 2 rpm steps, 3 cycles, blocks of zeros.
pub(crate) fn gin(frames: u32) -> Vec<u8> {
    let mut d = b"Gnsu20\0\0".to_vec();
    for v in [1000.0f32.to_bits(), 7000.0f32.to_bits(), 2, 3, frames, 22050] {
        d.extend_from_slice(&v.to_le_bytes());
    }
    for p in [0, frames / 2, frames - 1] {
        d.extend_from_slice(&p.to_le_bytes());
    }
    for c in [0, frames / 3, 2 * frames / 3, frames] {
        d.extend_from_slice(&c.to_le_bytes());
    }
    d.resize(d.len() + (frames as usize).div_ceil(32) * 19, 0);
    d
}

#[test]
fn a_gin_header_reads_and_checks() {
    let g = gin(640);
    let h = gin_header(&g).unwrap();
    assert_eq!((h.min_rpm, h.max_rpm, h.rate_hz, h.frames), (1000.0, 7000.0, 22050, 640));
    assert_eq!(h.rpm_positions, [0, 320, 639]);
    assert_eq!(gin_header(&g[..g.len() - 1]).unwrap_err().rule, Rule::Aud5);
    // A decel recording's table falls with the rpm (the game's `_DCL` files); one that goes both ways is refused.
    let mut h2 = h.clone();
    h2.rpm_positions = vec![639, 320, 0];
    h2.check().unwrap();
    h2.rpm_positions = vec![0, 639, 320];
    assert_eq!(h2.check().unwrap_err().rule, Rule::Aud5);
    let mut bad = g.clone();
    bad[0] = b'X';
    assert_eq!(gin_header(&bad).unwrap_err().rule, Rule::Aud5);
}

#[test]
fn a_recording_file_reads_back_and_is_checked_against_its_gin() {
    let g = gin(640);
    let r = recording_from_gin("MyCar_V8", Op::Add, "MyCar_V8.gin", &g).unwrap();
    let text = render_recording(&r);
    let back = parse_recording("MyCar_V8", text.as_bytes()).unwrap();
    assert_eq!(back, r);
    check_payload(&back, &g).unwrap();
    // Another GIN under the same file: refused.
    assert_eq!(check_payload(&back, &gin(672)).unwrap_err().rule, Rule::Aud5);
    // The rules.
    let f = |t: &str| parse_recording("MyCar_V8", t.as_bytes()).unwrap_err().rule;
    assert_eq!(f(&text.replace("op = \"add\"\n", "")), Rule::Mrg3);
    // `flac` takes `source`, not `data`.
    assert_eq!(f(&text.replace("format = \"gin\"", "format = \"flac\"")), Rule::Conv4);
    // A FLAC recording: the tables in the file, the samples in the FLAC (checked by `check_flac`).
    let flac = Recording { format: Format::Flac, file: "MyCar_V8.flac".into(), bytes: 0, ..r.clone() };
    let ft = render_recording(&flac);
    assert_eq!(parse_recording("MyCar_V8", ft.as_bytes()).unwrap(), flac);
    check_flac(&flac, 1, 16, 22050, 640).unwrap();
    for (ch, bits, rate, n) in [(2, 16, 22050, 640), (1, 24, 22050, 640), (1, 16, 44100, 640), (1, 16, 22050, 641)] {
        assert_eq!(check_flac(&flac, ch, bits, rate, n).unwrap_err().rule, Rule::Aud3);
    }
    assert_eq!(f(&text.replace("file = \"MyCar_V8.gin\"", "file = \"../x.gin\"")), Rule::Aud12);
    assert_eq!(f(&text.replace("max_rpm = ", "max_rpm = 1.0\nx_max = ")), Rule::Conv4);
    assert_eq!(f(&text.replace("rate_hz = 22050", "rate_hz = 100")), Rule::Aud5);
    assert_eq!(parse_recording("Other", text.as_bytes()).unwrap_err().rule, Rule::Conv6);
}

#[test]
fn the_assignment_reads_back_and_refuses_doubles() {
    let f = AssignmentFile {
        cars: vec![
            Assignment { car: "350Z".into(), levels: vec![0, 1, 2, 3], accel: "MyCar_V8".into(), decel: None },
            Assignment {
                car: "PEUGOT".into(),
                levels: vec![2],
                accel: "GIN_Mazda_RX7".into(),
                decel: Some("MyCar_DCL".into()),
            },
        ],
    };
    let text = render_assignment(&f);
    assert_eq!(parse_assignment(text.as_bytes()).unwrap(), f);
    let p = |t: &str| parse_assignment(t.as_bytes()).unwrap_err().rule;
    let head = "schema = \"ob.engine-assignment/1.0\"\n";
    assert_eq!(p(&format!("{head}[[car]]\ntype = \"350Z\"\naccel = \"MyCar\"\n")), Rule::Aud13);
    assert_eq!(
        p(&format!("{head}[[car]]\ntype = \"350Z\"\nlevels = [4]\naccel = \"engine-recording:A\"\n")),
        Rule::Aud13
    );
    assert_eq!(
        p(&format!(
            "{head}[[car]]\ntype = \"350Z\"\naccel = \"engine-recording:A\"\n[[car]]\ntype = \"350z\"\nlevels = [1]\naccel = \"engine-recording:B\"\n"
        )),
        Rule::Aud13
    );
    assert_eq!(p(&format!("{head}[[car]]\ntype = \"350Z\"\n")), Rule::Conv5);
}

#[test]
fn the_stronger_pack_wins_and_no_pack_changes_nothing() {
    let s = ob_testkit::Scratch::new("engine-sounds-load");
    let dir = s.path().to_path_buf();
    let mut roots = Vec::new();
    for (id, frames, accel) in [("weak", 640u32, "A"), ("strong", 672, "B")] {
        let root = dir.join(id);
        let rec = root.join(RECORDINGS_DIR);
        std::fs::create_dir_all(&rec).unwrap();
        let g = gin(frames);
        let r = recording_from_gin("MyCar_V8", Op::Add, "MyCar_V8.gin", &g).unwrap();
        std::fs::write(rec.join("MyCar_V8.gin"), &g).unwrap();
        std::fs::write(rec.join("MyCar_V8.toml"), render_recording(&r)).unwrap();
        let a = AssignmentFile {
            cars: vec![Assignment { car: "350Z".into(), levels: vec![0], accel: accel.into(), decel: None }],
        };
        std::fs::write(root.join(ASSIGNMENT_FILE), render_assignment(&a)).unwrap();
        roots.push((id.to_string(), root));
    }
    // A broken file of the weak pack is left out with its reason; the rest still loads.
    std::fs::write(dir.join("weak").join(RECORDINGS_DIR).join("Broken.toml"), "schema = \"ob.engine-recording/1.0\"\n")
        .unwrap();
    let (l, refused) = load(&roots);
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert_eq!(refused[0].pack.as_deref(), Some("weak"));
    assert_eq!(l.recording("mycar_v8").unwrap().1.header.frames, 672);
    assert_eq!(l.assigned("350z", 0).unwrap().1.accel, "B");
    assert!(l.assigned("350Z", 1).is_none());
    let (none, r) = load(&[]);
    assert!(none.is_empty() && r.is_empty());
}
