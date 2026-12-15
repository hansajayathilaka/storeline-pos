//! The file sink writes every output unit as its own file (F14-FR-004).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use sl_app::render::{PrintSink, RenderFormat, SinkJob};
use sl_infra_print::FileSink;

#[test]
fn f14_fr_004_svg_pages_are_written_as_separate_p_files() {
    let dir = tempfile::tempdir().unwrap();
    let sink = FileSink::at(dir.path());
    let pages = vec![
        b"<svg xmlns=\"http://www.w3.org/2000/svg\"></svg>".to_vec(),
        b"<svg xmlns=\"http://www.w3.org/2000/svg\"><g/></svg>".to_vec(),
    ];
    let names = sink
        .deliver(&SinkJob {
            name: "label-job-7",
            format: RenderFormat::Svg,
            payloads: &pages,
            printer_profile_id: None,
        })
        .unwrap();
    assert_eq!(names, "label-job-7-p1.svg, label-job-7-p2.svg");
    assert_eq!(
        std::fs::read(dir.path().join("label-job-7-p1.svg")).unwrap(),
        pages[0]
    );
    assert_eq!(
        std::fs::read(dir.path().join("label-job-7-p2.svg")).unwrap(),
        pages[1]
    );
}

#[test]
fn f14_fr_004_single_text_stream_keeps_its_plain_name() {
    let dir = tempfile::tempdir().unwrap();
    let sink = FileSink::at(dir.path());
    let stream = vec![b"INVOICE\x0c".to_vec()];
    let names = sink
        .deliver(&SinkJob {
            name: "invoice-1",
            format: RenderFormat::Text,
            payloads: &stream,
            printer_profile_id: None,
        })
        .unwrap();
    assert_eq!(names, "invoice-1.prn");
    assert!(dir.path().join("invoice-1.prn").exists());
}

#[test]
fn f14_fr_004_empty_job_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let sink = FileSink::at(dir.path());
    let none: Vec<Vec<u8>> = Vec::new();
    let result = sink.deliver(&SinkJob {
        name: "label-job-8",
        format: RenderFormat::Svg,
        payloads: &none,
        printer_profile_id: None,
    });
    assert!(result.is_err());
    assert!(!dir.path().join("label-job-8-p1.svg").exists());
}
