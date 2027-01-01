//! New receipts from files.

use crate::desk::Desk;
use gpui_kit::*;
use groschen_client::{NewFile, is_receipt_file, kind_of};
use groschen_model::Action;
use std::path::PathBuf;

impl Desk {
    pub fn choose_files(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.choose_files_for(None, window, cx);
    }

    /// `receipt`: adds them to this one.
    pub fn choose_files_for(&mut self, receipt: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        let asked = cx.prompt_for_paths(PathPromptOptions { files: true, directories: false, multiple: true, prompt: Some("Hinzufügen".into()) });
        cx.spawn_in(window, async move |this, cx| {
            if let Ok(Ok(Some(paths))) = asked.await {
                this.update_in(cx, |this, w, cx| this.take_paths(paths, receipt, w, cx)).ok();
            }
        })
        .detach();
    }

    /// Every file becomes a receipt, or all of them go to `receipt`.
    pub fn take_paths(&mut self, paths: Vec<PathBuf>, receipt: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        cx.spawn_in(window, async move |this, cx| {
            let read = cx
                .background_spawn(async move {
                    paths.into_iter().map(|p| {
                        let name = p.file_name().unwrap_or_default().to_string_lossy().into_owned();
                        let data = std::fs::read(&p).map_err(|_| format!("„{name}“ lässt sich nicht öffnen."))?;
                        if is_receipt_file(kind_of(&name, &data)) { Ok(NewFile { name, data, ..Default::default() }) } else { Err(format!("„{name}“ ist kein Bild, kein PDF und keine E-Rechnung.")) }
                    }).collect::<Vec<Result<NewFile, String>>>()
                })
                .await;
            this.update_in(cx, |this, w, cx| {
                let mut files = vec![];
                for r in read {
                    match r {
                        Ok(f) => files.push(f),
                        Err(e) => this.say(e, cx),
                    }
                }
                this.take_files(files, receipt, w, cx);
            })
            .ok();
        })
        .detach();
    }

    pub fn take_files(&mut self, files: Vec<NewFile>, receipt: Option<String>, window: &mut Window, cx: &mut Context<Self>) {
        if files.is_empty() {
            return;
        }
        if let Some(receipt) = receipt {
            match self.client.take_files(files) {
                Ok(files) => {
                    self.act(Action::AddFiles { receipt, files }, cx);
                }
                Err(e) => self.say(e.to_string(), cx),
            }
            return self.refresh(window, cx);
        }
        let mut last = None;
        for f in files {
            match self.client.add(vec![f], "", vec![]) {
                Ok(id) => last = Some(id),
                Err(e) => self.say(e.to_string(), cx),
            }
        }
        self.refresh(window, cx);
        if let Some(id) = last {
            self.open(Some(id.clone()), window, cx);
            self.reveal(&id);
        }
    }
}
