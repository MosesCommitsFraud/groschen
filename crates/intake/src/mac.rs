//! The Mac's own text recognition and picture decoders.

use crate::lines::Word;
use objc2::AnyThread;
use objc2::rc::{Retained, autoreleasepool};
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep};
use objc2_foundation::{NSArray, NSData, NSDictionary, NSString};
use objc2_vision::{VNImageRequestHandler, VNRecognizeTextRequest, VNRequest};

pub fn recognise(picture: &[u8]) -> Option<Vec<Word>> {
    autoreleasepool(|_| {
        let request = VNRecognizeTextRequest::new();
        request.setRecognitionLanguages(&NSArray::from_retained_slice(&[NSString::from_str("de-DE"), NSString::from_str("en-US")]));
        // it would turn numbers and names into words it knows
        request.setUsesLanguageCorrection(false);
        let options = NSDictionary::new();
        let handler = VNImageRequestHandler::initWithData_options(VNImageRequestHandler::alloc(), &NSData::with_bytes(picture), &options);
        let up: Retained<VNRequest> = Retained::into_super(Retained::into_super(request.clone()));
        handler.performRequests_error(&NSArray::from_retained_slice(&[up])).ok()?;
        let found = request.results()?;
        // the unit is the picture itself, which is taller than wide or the other way round
        let (w, h) = image::ImageReader::new(std::io::Cursor::new(picture)).with_guessed_format().ok()?.into_dimensions().ok().map(|(w, h)| (w as f64, h as f64))?;
        Some(
            found
                .iter()
                .filter_map(|o| {
                    let text = o.topCandidates(1).firstObject()?.string().to_string();
                    // SAFETY: only reads
                    let b = unsafe { o.boundingBox() };
                    Some(Word { text, x: b.origin.x * w, y: (1. - b.origin.y - b.size.height) * h, w: b.size.width * w, h: b.size.height * h })
                })
                .collect(),
        )
    })
}

pub fn to_jpeg(picture: &[u8]) -> Option<Vec<u8>> {
    autoreleasepool(|_| {
        let rep = NSBitmapImageRep::imageRepWithData(&NSData::with_bytes(picture))?;
        // SAFETY: an empty dictionary has no values of a wrong type
        let j = unsafe { rep.representationUsingType_properties(NSBitmapImageFileType::JPEG, &NSDictionary::new()) }?;
        Some(j.to_vec())
    })
}
