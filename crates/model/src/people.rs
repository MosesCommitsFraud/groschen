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

impl Lists {
    /// What a new server starts with.
    pub fn preset() -> Self {
        let categories = [
            ("fahrt", "Fahrt"),
            (LODGING, "Übernachtung"),
            (MEAL, "Bewirtung"),
            (FOOD, "Verpflegung"),
            ("tanken", "Tanken und Laden"),
            ("parken", "Parken und Maut"),
            ("buero", "Büromaterial"),
            ("technik", "Technik und Software"),
            ("porto", "Porto und Versand"),
            ("telefon", "Telefon und Internet"),
            ("weiterbildung", "Weiterbildung"),
            ("sonstiges", "Sonstiges"),
        ];
        Self { categories: categories.map(|(id, name)| Item { id: id.into(), name: name.into(), retired: false }).into(), ..Default::default() }
    }

    pub fn category(&self, id: &str) -> Option<&str> {
        self.categories.iter().find(|c| c.id == id).map(|c| c.name.as_str())
    }

    pub fn cost_center(&self, id: &str) -> Option<String> {
        self.cost_centers.iter().find(|c| c.id == id).map(CostCenter::label)
    }
}
