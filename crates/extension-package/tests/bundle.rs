use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sodashitsu_extension_package::{
    Builder, CONTAINER_BYTES, Error, FILE_BYTES, HEADER_BYTES, Manifest, Package, PackageHeader,
};

fn manifest(paths: &[&str]) -> Manifest {
    let value = json!({"schema_version":1,"id":"test","version":"1.0.0","name":"日本語😀","description":"metadata","execution":{"kind":"javascript","entry":paths[0]},"files":paths.iter().map(|path|json!({"path":path,"executable":false})).collect::<Vec<_>>()});
    Manifest::parse(value.to_string().as_bytes()).unwrap()
}
fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
fn packed(paths: &[&str], data: &[&[u8]]) -> Vec<u8> {
    let mut builder = Builder::new(manifest(paths));
    for (path, data) in paths.iter().zip(data) {
        builder.push(path, data).unwrap();
    }
    builder.finish().unwrap()
}
fn parts(bytes: &[u8]) -> (Value, &[u8]) {
    let end = 12 + u32::from_le_bytes(bytes[8..12].try_into().unwrap()) as usize;
    (
        serde_json::from_slice(&bytes[12..end]).unwrap(),
        &bytes[end..],
    )
}
fn wire(header: &Value, payload: &[u8]) -> Vec<u8> {
    let header = header.to_string();
    let mut bytes = b"SODAPKG\x01".to_vec();
    bytes.extend_from_slice(&(header.len() as u32).to_le_bytes());
    bytes.extend_from_slice(header.as_bytes());
    bytes.extend_from_slice(payload);
    bytes
}
#[test]
fn header_preserves_original_bytes_and_does_not_claim_payload_integrity() {
    let original = packed(&["entry.mjs", "empty"], &[b"private payload", b""]);
    let (mut value, payload) = parts(&original);
    // Arbitrary, valid hash: a header-only parse cannot authenticate payload.
    value["files"][0]["sha256"] = json!("0".repeat(64));
    let text = serde_json::to_string_pretty(&value).unwrap();
    let mut header = b"SODAPKG\x01".to_vec();
    header.extend_from_slice(&(text.len() as u32).to_le_bytes());
    header.extend_from_slice(text.as_bytes());
    let parsed = PackageHeader::parse(&header).unwrap();
    assert_eq!(parsed.raw(), header);
    assert_eq!(parsed.raw().as_ptr(), header.as_ptr());
    assert_eq!(parsed.files().len(), 2);
    assert_eq!(parsed.container_bytes(), header.len() + payload.len());
    assert_eq!(parsed.manifest().id(), "test");
    assert!(!format!("{parsed:?}").contains("日本語"));
    let mut full = header.clone();
    full.extend_from_slice(payload);
    assert_eq!(Package::parse(&full).unwrap_err(), Error::Integrity);
    assert_eq!(PackageHeader::parse(&full).unwrap_err(), Error::Shape);
    let good = Package::parse(&original).unwrap();
    assert_eq!(good.header().raw(), &original[..good.header().raw().len()]);
}
#[test]
fn header_alone_rejects_invalid_associations_truncation_and_aggregate_limits() {
    let bytes = packed(&["entry.mjs"], &[b"data"]);
    let (header, _) = parts(&bytes);
    let raw = wire(&header, &[]);
    for length in 0..raw.len() {
        assert!(PackageHeader::parse(&raw[..length]).is_err());
    }
    for (field, invalid) in [
        ("path", json!("other.mjs")),
        ("bytes", json!(FILE_BYTES + 1)),
        ("sha256", json!("f".repeat(63))),
    ] {
        let mut bad = header.clone();
        bad["files"][0][field] = invalid;
        assert!(PackageHeader::parse(&wire(&bad, &[])).is_err(), "{field}");
    }
    let paths = ["entry.mjs", "a", "b", "c"];
    let mut large = Builder::new(manifest(&paths));
    for path in paths {
        large.push(path, b"").unwrap();
    }
    let bytes = large.finish().unwrap();
    let (mut header, _) = parts(&bytes);
    for record in header["files"].as_array_mut().unwrap() {
        record["bytes"] = json!(FILE_BYTES);
    }
    assert_eq!(
        PackageHeader::parse(&wire(&header, &[])).unwrap_err(),
        Error::Limit
    );
}
#[test]
fn current_binary_container_roundtrips_borrowed_payload_and_inert_metadata() {
    let paths = ["extension.mjs", "asset.bin", "empty"];
    let data: [&[u8]; 3] = [
        b"PRIVATE_PAYLOAD_DO_NOT_LOG",
        &[0, 255, 128, 13, 10, 0],
        b"",
    ];
    let bytes = packed(&paths, &data);
    let package = Package::parse(&bytes).unwrap();
    assert_eq!(package.manifest().name(), "日本語😀");
    assert_eq!(package.digest(), digest(&bytes));
    for (index, data) in data.iter().enumerate() {
        assert_eq!(package.file_data(index).unwrap(), *data);
    }
    assert_eq!(package.file_data(3), None);
    let (_, raw) = parts(&bytes);
    assert_eq!(package.file_data(0).unwrap().as_ptr(), raw.as_ptr());
    let files: Vec<_> = package.files().collect();
    assert_eq!(files.len(), 3);
    assert_eq!(files[1].path, "asset.bin");
    assert_eq!(files[1].sha256, digest(data[1]));
    assert!(!files[0].executable);
    let metadata = package.metadata();
    let value = serde_json::to_value(&metadata).unwrap();
    assert_eq!(value["bytes"], bytes.len());
    assert_eq!(value["files"][2]["bytes"], 0);
    for text in [
        value.to_string(),
        format!("{package:?} {metadata:?} {:?}", files[0]),
    ] {
        assert!(!text.contains("PRIVATE_PAYLOAD_DO_NOT_LOG"));
    }
    assert!(!format!("{package:?}").contains("日本語"));
}
#[test]
fn truncated_wrong_magic_unknown_version_old_json_and_extra_tail_are_rejected() {
    let bytes = packed(&["entry.mjs"], &[b"hello"]);
    for length in 0..12 {
        assert_eq!(
            Package::parse(&bytes[..length]).unwrap_err(),
            Error::Truncated
        );
    }
    let mut wrong = bytes.clone();
    wrong[0] = b'X';
    assert_eq!(Package::parse(&wrong).unwrap_err(), Error::Shape);
    let mut future = bytes.clone();
    future[7] = 2;
    assert_eq!(Package::parse(&future).unwrap_err(), Error::Version);
    assert!(
        Package::parse(br#"{"format":"sodashitsu-plugin","version":1,"manifest":{},"files":[]}"#)
            .is_err()
    );
    let mut extra = bytes.clone();
    extra.push(0);
    assert_eq!(Package::parse(&extra).unwrap_err(), Error::Shape);
    assert_eq!(
        Package::parse(&bytes[..bytes.len() - 1]).unwrap_err(),
        Error::Truncated
    );
    let mut shortened = bytes.clone();
    shortened[8..12].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(Package::parse(&shortened).unwrap_err(), Error::Limit);
}
#[test]
fn strict_header_json_shape_depth_nodes_and_exact_header_budget() {
    let bytes = packed(&["entry.mjs"], &[b""]);
    let (header, payload) = parts(&bytes);
    let mut duplicate = header.to_string();
    duplicate.insert_str(1, "\"files\":[],");
    let mut raw = b"SODAPKG\x01".to_vec();
    raw.extend_from_slice(&(duplicate.len() as u32).to_le_bytes());
    raw.extend_from_slice(duplicate.as_bytes());
    assert_eq!(Package::parse(&raw).unwrap_err(), Error::Json);
    let mut bad = bytes.clone();
    bad[12] = 255;
    assert_eq!(Package::parse(&bad).unwrap_err(), Error::Json);
    let mut extra = header.clone();
    extra["extra"] = json!(true);
    assert_eq!(
        Package::parse(&wire(&extra, payload)).unwrap_err(),
        Error::Shape
    );
    let mut future = header.clone();
    future["manifest"]["schema_version"] = json!(2);
    assert_eq!(
        Package::parse(&wire(&future, payload)).unwrap_err(),
        Error::Version
    );
    let mut padded = header.to_string().into_bytes();
    padded.resize(HEADER_BYTES, b' ');
    let mut exact = b"SODAPKG\x01".to_vec();
    exact.extend_from_slice(&(padded.len() as u32).to_le_bytes());
    exact.extend_from_slice(&padded);
    assert!(Package::parse(&exact).is_ok());
    exact[8..12].copy_from_slice(&((HEADER_BYTES + 1) as u32).to_le_bytes());
    exact.push(b' ');
    assert_eq!(Package::parse(&exact).unwrap_err(), Error::Limit);
    let mut depth = header.clone();
    depth["extra"] =
        serde_json::from_str::<Value>(&format!("{}0{}", "[".repeat(17), "]".repeat(17))).unwrap();
    assert_eq!(
        Package::parse(&wire(&depth, b"")).unwrap_err(),
        Error::Limit
    );
    let mut nodes = header;
    nodes["extra"] = json!(vec![0; 8192]);
    assert_eq!(
        Package::parse(&wire(&nodes, b"")).unwrap_err(),
        Error::Limit
    );
}
#[test]
fn hashes_association_record_order_count_and_lengths_are_validated_before_exposure() {
    let bytes = packed(&["entry.mjs", "asset"], &[b"abc", b"def"]);
    let (header, payload) = parts(&bytes);
    let mut tampered = bytes.clone();
    *tampered.last_mut().unwrap() ^= 1;
    assert_eq!(Package::parse(&tampered).unwrap_err(), Error::Integrity);
    for changed in [json!("wrong"), json!(digest(b"abc").to_uppercase())] {
        let mut h = header.clone();
        h["files"][0]["sha256"] = changed;
        assert_eq!(
            Package::parse(&wire(&h, payload)).unwrap_err(),
            Error::Value
        );
    }
    let mut wrong = header.clone();
    wrong["files"][0]["sha256"] = json!("0".repeat(64));
    assert_eq!(
        Package::parse(&wire(&wrong, payload)).unwrap_err(),
        Error::Integrity
    );
    let mut path = header.clone();
    path["files"][0]["path"] = json!("../escape");
    assert_eq!(
        Package::parse(&wire(&path, payload)).unwrap_err(),
        Error::Path
    );
    let mut order = header.clone();
    order["files"].as_array_mut().unwrap().reverse();
    assert_eq!(
        Package::parse(&wire(&order, payload)).unwrap_err(),
        Error::Path
    );
    let mut missing = header.clone();
    missing["files"].as_array_mut().unwrap().pop();
    assert_eq!(
        Package::parse(&wire(&missing, payload)).unwrap_err(),
        Error::Shape
    );
    let mut duplicate = header.clone();
    duplicate["files"]
        .as_array_mut()
        .unwrap()
        .push(header["files"][0].clone());
    assert_eq!(
        Package::parse(&wire(&duplicate, payload)).unwrap_err(),
        Error::Shape
    );
    let mut oversized = header.clone();
    oversized["files"][0]["bytes"] = json!(u64::MAX);
    assert_eq!(
        Package::parse(&wire(&oversized, payload)).unwrap_err(),
        Error::Limit
    );
    let mut negative = header;
    negative["files"][0]["bytes"] = json!(-1);
    assert_eq!(
        Package::parse(&wire(&negative, payload)).unwrap_err(),
        Error::Shape
    );
}
#[test]
fn failed_push_poison_is_permanent_and_finish_requires_every_declared_file() {
    let mut builder = Builder::new(manifest(&["entry.mjs", "asset"]));
    builder.push("entry.mjs", b"ok").unwrap();
    assert_eq!(builder.finish().unwrap_err(), Error::Shape);
    let mut builder = Builder::new(manifest(&["entry.mjs"]));
    assert_eq!(builder.push("wrong", b"PRIVATE").unwrap_err(), Error::Path);
    assert_eq!(
        builder.push("entry.mjs", b"ok").unwrap_err(),
        Error::Poisoned
    );
    assert_eq!(builder.finish().unwrap_err(), Error::Poisoned);
    let mut builder = Builder::new(manifest(&["entry.mjs"]));
    builder.push("entry.mjs", b"ok").unwrap();
    assert_eq!(builder.push("extra", b"no").unwrap_err(), Error::Shape);
    assert_eq!(builder.finish().unwrap_err(), Error::Poisoned);
}
#[test]
fn all_128_files_including_empty_payloads_retain_their_own_metadata() {
    let mut paths = vec!["entry.mjs".to_owned()];
    for index in 1..128 {
        paths.push(format!("dir/file-{index}"));
    }
    let refs: Vec<_> = paths.iter().map(String::as_str).collect();
    let mut builder = Builder::new(manifest(&refs));
    for path in &paths {
        builder.push(path, b"").unwrap();
    }
    let bytes = builder.finish().unwrap();
    let package = Package::parse(&bytes).unwrap();
    assert_eq!(package.files().len(), 128);
    for index in 0..128 {
        assert_eq!(package.file_data(index).unwrap(), b"");
    }
}
#[test]
fn exact_file_and_global_byte_limits_include_header_and_one_over_is_rejected() {
    let paths = ["entry.mjs", "one", "two", "three"];
    let value = manifest(&paths).as_value();
    let records = paths
        .iter()
        .map(|path| json!({"path":path,"bytes":FILE_BYTES,"sha256":"0".repeat(64)}))
        .collect::<Vec<_>>();
    let overhead = 12 + json!({"manifest":value,"files":records}).to_string().len();
    let last = FILE_BYTES - overhead;
    assert_eq!(last.to_string().len(), FILE_BYTES.to_string().len());
    let data = vec![7; FILE_BYTES + 1];
    let mut overfile = Builder::new(manifest(&["entry.mjs"]));
    assert_eq!(overfile.push("entry.mjs", &data).unwrap_err(), Error::Limit);
    for extra in [0, 1] {
        let mut builder = Builder::new(manifest(&paths));
        for path in &paths[..3] {
            builder.push(path, &data[..FILE_BYTES]).unwrap();
        }
        builder.push(paths[3], &data[..last + extra]).unwrap();
        if extra == 0 {
            let bytes = builder.finish().unwrap();
            assert_eq!(bytes.len(), CONTAINER_BYTES);
            assert!(Package::parse(&bytes).is_ok());
        } else {
            assert!(matches!(builder.finish(), Err(Error::Limit)));
        }
    }
    let bytes = vec![0; CONTAINER_BYTES + 1];
    assert_eq!(Package::parse(&bytes).unwrap_err(), Error::Limit);
}
