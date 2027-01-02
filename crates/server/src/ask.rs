//! Questions to the AI about the receipts. What it gets to see is put together here and not by the device: nobody can
//! ask about receipts they may not see. Questions and answers are neither stored nor logged.

use crate::server::Server;
use crate::store::Refused;
use groschen_link::ai::{AiError, AiServer};
use groschen_link::proto::{ErrorCode, MAX_BEFORE, MAX_QUESTION, Reply, Told, Turn};
use groschen_reading::talk::{LITTLE_ROOM, ROOM};
use std::time::Duration;

pub const AT_ONCE: usize = 2;
const PER_HOUR: usize = 60;
const TIMEOUT: Duration = Duration::from_secs(120);

impl Server {
    pub(crate) async fn ask(&self, device: &str, question: &str, before: &[Turn], all: bool) -> Result<Reply, Refused> {
        self.store.who(device)?;
        if !self.config.has_ai() {
            return Err(Refused(ErrorCode::Ai, "Auf dem Server ist keine KI eingerichtet.".into()));
        }
        if question.trim().is_empty() {
            return Err(Refused(ErrorCode::Invalid, "Die Frage ist leer.".into()));
        }
        if question.len() > MAX_QUESTION || before.len() > MAX_BEFORE {
            return Err(Refused(ErrorCode::Limit, "Die Frage ist zu lang".into()));
        }
        // before it counts: refused is refused
        let (store, d) = (self.store.clone(), device.to_string());
        let material = tokio::task::spawn_blocking(move || store.material(&d, all)).await.map_err(|e| Refused(ErrorCode::Internal, e.to_string()))??;
        self.asked.once_more(device, PER_HOUR, "Fragen")?;
        let _slot = self.questions.acquire().await.map_err(|e| Refused(ErrorCode::Internal, e.to_string()))?;
        let chosen = self.store.chosen()?;
        let model = [chosen.ask, chosen.read].into_iter().find(|m| !m.is_empty()).unwrap_or_else(|| self.config.ai.model.clone());
        let ai = AiServer { model, ..self.config.ai.clone() };
        let before: Vec<(String, String)> = before.iter().map(|t| (t.question.clone(), t.answer.clone())).collect();
        let mut problem = String::new();
        // a model with little memory refuses the long list, but may manage the short one
        for room in [ROOM, LITTLE_ROOM] {
            let (q, book) = material.question(question, &before, room);
            match ai.ask(&q, TIMEOUT).await {
                Ok(a) => match book.told(&a.data) {
                    Some(t) => return Ok(Reply::Told(Told { text: t.text, cites: t.cites, doubtful: t.doubtful, left_out: material.left_out as u64, model: a.model })),
                    None => problem = "Die KI hat nichts geantwortet.".into(),
                },
                Err(AiError::Failed(e)) => problem = e,
                Err(e) => return Err(Refused(ErrorCode::Ai, e.to_string())),
            }
        }
        Err(Refused(ErrorCode::Ai, problem))
    }
}
