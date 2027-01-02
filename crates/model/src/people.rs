//! Who uses it, and the lists the admin keeps.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Person {
    pub id: String,
    pub name: String,
    pub access: Access,
    pub admin: bool,
    /// Preset for new receipts.
    pub cost_center: String,
    pub created: i64,
    pub rev: u64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Access {
    /// Has said the company code and waits for an admin.
    #[default]
    Waiting,
    Active,
    /// Has left. The receipts stay.
    Blocked,
}

/// What the admin keeps for everybody.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lists {
    pub categories: Vec<Item>,
    pub cost_centers: Vec<CostCenter>,
    /// Suggestions; other customers and projects can be entered freely.
    pub projects: Vec<Item>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Item {
    pub id: String,
    pub name: String,
    /// No longer offered, but still shown where it was used.
    pub retired: bool,
    /// Name of a Phosphor icon, for categories. Empty = the usual one, see [`Lists::icon`].
    pub icon: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CostCenter {
    pub id: String,
    pub number: String,
    pub name: String,
    pub retired: bool,
}

impl CostCenter {
    pub fn label(&self) -> String {
        [self.number.as_str(), self.name.as_str()].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ")
    }
}

/// Ids of the preset categories. Everything else about them can be changed.
pub const MEAL: &str = "bewirtung";
pub const LODGING: &str = "uebernachtung";
/// Eating on the way, which the allowance for a trip already covers.
pub const FOOD: &str = "verpflegung";

/// What does not fit anywhere else; stands last.
const OTHER: &str = "sonstiges";

/// Id, name and icon.
const PRESET: [(&str, &str, &str); 20] = [
    ("fahrt", "Fahrt", "train-simple"),
    ("flug", "Flug", "airplane"),
    ("mietwagen", "Mietwagen", "car-simple"),
    (LODGING, "Übernachtung", "bed"),
    (MEAL, "Bewirtung", "fork-knife"),
    (FOOD, "Verpflegung", "coffee"),
    ("tanken", "Tanken und Laden", "gas-pump"),
    ("parken", "Parken und Maut", "letter-circle-p"),
    ("eintritt", "Messe und Eintritt", "ticket"),
    ("geschenke", "Geschenke", "gift"),
    ("buero", "Büromaterial", "package"),
    ("technik", "Technik und Software", "laptop"),
    ("werkzeug", "Werkzeug und Material", "wrench"),
    ("kleidung", "Arbeitskleidung", "t-shirt"),
    ("literatur", "Bücher und Zeitschriften", "book-open"),
    ("porto", "Porto und Versand", "envelope-simple"),
    ("telefon", "Telefon und Internet", "phone"),
    ("weiterbildung", "Weiterbildung", "graduation-cap"),
    ("gebuehren", "Gebühren", "bank"),
    (OTHER, "Sonstiges", "tag"),
];

impl Lists {
    /// What a new server starts with.
    pub fn preset() -> Self {
        Self { categories: PRESET.map(|(id, name, icon)| Item { id: id.into(), name: name.into(), icon: icon.into(), retired: false }).into(), ..Default::default() }
    }

    /// The icon of a category: its own, that of a preset one, or a tag.
    pub fn icon(&self, id: &str) -> &str {
        let own = self.categories.iter().find(|c| c.id == id).map(|c| c.icon.as_str()).filter(|i| !i.is_empty());
        own.or_else(|| PRESET.iter().find(|p| p.0 == id).map(|p| p.2)).unwrap_or(if id.is_empty() { "receipt" } else { "tag" })
    }

    /// Adds the categories whose id is not there yet, before the one for everything else. Returns whether there were any.
    pub fn add_categories(&mut self, more: &[Item]) -> bool {
        let new: Vec<_> = more.iter().filter(|m| !self.categories.iter().any(|c| c.id == m.id)).cloned().collect();
        let at = self.categories.iter().position(|c| c.id == OTHER).unwrap_or(self.categories.len());
        let any = !new.is_empty();
        self.categories.splice(at..at, new);
        any
    }

    pub fn category(&self, id: &str) -> Option<&str> {
        self.categories.iter().find(|c| c.id == id).map(|c| c.name.as_str())
    }

    pub fn cost_center(&self, id: &str) -> Option<String> {
        self.cost_centers.iter().find(|c| c.id == id).map(CostCenter::label)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn categories_have_icons_and_new_ones_come_before_the_last() {
        let mut l = Lists::preset();
        let own = Item { id: "x".into(), name: "Blumen".into(), icon: "flower".into(), ..Default::default() };
        assert!(l.add_categories(&[own.clone(), Item { id: "fahrt".into(), name: "anders".into(), ..Default::default() }]));
        assert!(!l.add_categories(&[own]));
        assert_eq!((l.icon("x"), l.icon("fahrt"), l.icon(""), l.icon("weg")), ("flower", "train-simple", "receipt", "tag"));
        assert_eq!((l.category("fahrt"), l.categories.last().map(|c| c.id.as_str())), (Some("Fahrt"), Some("sonstiges")));
        // from a server that knows no icons yet
        l.categories.iter_mut().for_each(|c| c.icon.clear());
        assert_eq!((l.icon("flug"), l.icon("x")), ("airplane", "tag"));
    }
}
