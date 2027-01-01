//! Every made-up receipt has to come out as what is really on it.

mod common;

use common::*;
use groschen_model::{Field, Fields, HintKind, Source};
use groschen_samples::{ALL, truth};

fn doubts(r: &groschen_model::Receipt) -> Vec<(Field, String)> {
    r.doubts().map(|(f, d)| (f, d.to_string())).collect()
}

/// The fields that are on the paper.
fn paper(f: &Fields) -> Fields {
    Fields { trip: String::new(), euro: None, category: String::new(), ..f.clone() }
}

#[tokio::test]
async fn samples_come_out_right_with_and_without_text() {
    for s in ALL {
        for with_text in [true, false] {
            let (r, disk) = handed_in(s, with_text);
            let name = s.name;
            let fake = Fake::new(move |a| match a.task.as_str() {
                "lines" => Say::Json(copied(&groschen_samples::text(ALL.iter().find(|s| s.name == name).unwrap()))),
                _ => Say::Json(good(name)),
            })
            .await;
            let ctx = ctx();
            let (r, _) = run(&r, &disk, &ctx, &fake).await.unwrap();
            assert_eq!(paper(&r.fields), truth(name), "{name} {with_text}");
            assert_eq!(doubts(&r), [], "{name} {with_text}");
            let till = groschen_samples::till_code(name).is_some();
            assert_eq!(r.marks[&Field::Gross].source == Source::Exact, till, "{name}");
            assert_eq!(r.hints.iter().any(|h| h.kind == HintKind::Confirmed), till, "{name}");
            // one question with text, a second look without
            assert_eq!(fake.tasks().len(), if with_text || till { 1 } else { 2 }, "{name}");
            if name == "schweiz" {
                assert_eq!(r.fields.euro, Some(3697));
            }
        }
    }
}
