//! What shape each computer is, by the identifier its system gives its model (`catalog/machines/`). A row is
//! one line of machines, the shape they share, and every model identifier they go by, matched exactly as the
//! system gives it: nothing is read into an identifier's letters or numbers, and one no row lists has no shape.
use super::*;

/// The shape of a computer, as the rows give it.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    Laptop,
    Mini,
    Studio,
    Imac,
    Pro,
}

/// One line of machines: the shape they share and the identifiers they go by.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[cfg_attr(test, serde(deny_unknown_fields))]
pub struct Machines {
    pub id: String,
    pub shape: Shape,
    pub models: Vec<String>,
}

impl Catalog {
    /// The shape of the computer whose model goes by this identifier. Nothing when no row lists it exactly.
    pub fn shape_of(&self, model: &str) -> Option<Shape> {
        self.machines.iter().find(|row| row.models.iter().any(|m| m == model)).map(|row| row.shape)
    }
}

/// The shape of the computer whose model goes by this identifier, by the catalogue in use. Nothing when no
/// row lists it.
pub fn shape_of(model: &str) -> Option<Shape> {
    current().shape_of(model)
}

/// A model identifier as a system gives one: letters, then digits, a comma and digits.
fn identifier(model: &str) -> bool {
    let Some((head, minor)) = model.split_once(',') else { return false };
    let letters = head.bytes().take_while(u8::is_ascii_alphabetic).count();
    letters > 0 && letters < head.len() && head[letters..].bytes().all(|b| b.is_ascii_digit()) && !minor.is_empty() && minor.bytes().all(|b| b.is_ascii_digit())
}

/// Are the rows well formed? Each row's id is plain and its own; each identifier reads as one and is listed
/// once in the whole catalogue, so no identifier has two shapes.
pub(super) fn check_machines(rows: &[Machines]) -> Result<(), NotMachines> {
    for row in rows {
        if !form::plain(&row.id) || rows.iter().filter(|r| r.id == row.id).count() != 1 {
            return Err(NotMachines::RowId(row.id.clone()));
        }
        if row.models.is_empty() {
            return Err(NotMachines::NoModel(row.id.clone()));
        }
        for m in &row.models {
            if !identifier(m) {
                return Err(NotMachines::NotAnIdentifier { row: row.id.clone(), model: m.clone() });
            }
            if rows.iter().flat_map(|r| r.models.iter()).filter(|o| *o == m).count() != 1 {
                return Err(NotMachines::Twice(m.clone()));
            }
        }
    }
    Ok(())
}

/// Why the machine rows are not well formed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotMachines {
    /// A row's id is not plain, or two rows have it.
    RowId(String),
    /// A row lists no model.
    NoModel(String),
    /// What a row lists is not a model identifier.
    NotAnIdentifier { row: String, model: String },
    /// An identifier is listed twice in the whole catalogue.
    Twice(String),
}

impl std::fmt::Display for NotMachines {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            NotMachines::RowId(id) => write!(f, "\"{id}\" cannot be a machine row's id, or is there twice"),
            NotMachines::NoModel(id) => write!(f, "{id}: lists no model"),
            NotMachines::NotAnIdentifier { row, model } => write!(f, "{row}: \"{model}\" is not a model identifier"),
            NotMachines::Twice(m) => write!(f, "{m} is listed twice"),
        }
    }
}

/// The rows a later copy is taken with: every row this build has, as it has it, and the identifiers the copy
/// adds. An identifier this build knows keeps the shape it has here; the copy saying another is left out and
/// said. New identifiers in a row this build has go into it when the shape is the same.
pub(super) fn with_later(built: &[Machines], later: Vec<Machines>, left_out: &mut Vec<LeftOut>) -> Vec<Machines> {
    let mut rows = built.to_vec();
    for mut row in later {
        row.models.retain(|m| match built.iter().find(|b| b.models.contains(m)) {
            Some(b) if b.shape != row.shape => {
                left_out.push(LeftOut { row: row.id.clone(), why: Unused::ShapeHere { model: m.clone(), shape: b.shape } });
                false
            }
            Some(_) => false,
            None => true,
        });
        if row.models.is_empty() {
            continue;
        }
        match rows.iter_mut().find(|b| b.id == row.id) {
            Some(b) if b.shape == row.shape => row.models.into_iter().for_each(|m| if !b.models.contains(&m) { b.models.push(m) }),
            Some(_) => left_out.push(LeftOut { row: row.id.clone(), why: Unused::OtherShape }),
            None => rows.push(row),
        }
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_shape_is_found_by_an_exact_identifier() {
        let c = built();
        for (model, shape) in [("MacBookAir10,1", Shape::Laptop), ("Mac14,7", Shape::Laptop), ("Mac16,10", Shape::Mini), ("Macmini9,1", Shape::Mini), ("Mac13,1", Shape::Studio), ("iMac21,1", Shape::Imac), ("Mac14,8", Shape::Pro), ("MacPro7,1", Shape::Pro)] {
            assert_eq!(c.shape_of(model), Some(shape), "{model}");
        }
    }

    #[test]
    fn an_identifier_no_row_lists_has_no_shape_however_close() {
        let c = built();
        for model in ["Mac99,1", "Mac16", "mac16,10", "Mac16,10 ", "Mac16,1O", "MacBookPro", "", "Macmini9,10"] {
            assert_eq!(c.shape_of(model), None, "{model:?}");
        }
    }

    #[test]
    fn an_identifier_listed_twice_is_refused() {
        let row = |id: &str, shape, models: &[&str]| Machines { id: id.into(), shape, models: models.iter().map(|m| m.to_string()).collect() };
        assert!(check_machines(&[row("a", Shape::Laptop, &["Mac1,1"]), row("b", Shape::Mini, &["Mac2,1"])]).is_ok());
        assert_eq!(check_machines(&[row("a", Shape::Laptop, &["Mac1,1"]), row("b", Shape::Mini, &["Mac1,1"])]), Err(NotMachines::Twice("Mac1,1".into())));
        assert_eq!(check_machines(&[row("a", Shape::Laptop, &["Mac1,1", "Mac1,1"])]), Err(NotMachines::Twice("Mac1,1".into())));
        assert_eq!(check_machines(&[row("a", Shape::Laptop, &["Mac1"])]), Err(NotMachines::NotAnIdentifier { row: "a".into(), model: "Mac1".into() }));
        assert_eq!(check_machines(&[row("a", Shape::Laptop, &["Mac1,1"]), row("a", Shape::Mini, &["Mac2,1"])]), Err(NotMachines::RowId("a".into())));
        // the whole catalogue is held to it
        let mut c = read(BUILT_IN).unwrap();
        let first = c.machines[0].models[0].clone();
        c.machines[1].models.push(first.clone());
        assert_eq!(check_machines(&c.machines), Err(NotMachines::Twice(first)));
        // (what `check` says of it is words until its errors are typed)
        assert!(check(&c).is_err());
    }

    #[test]
    fn a_later_copy_adds_identifiers_and_never_changes_a_known_ones_shape() {
        let built = vec![Machines { id: "minis".into(), shape: Shape::Mini, models: vec!["Mac1,1".into()] }];
        let later = vec![
            Machines { id: "minis".into(), shape: Shape::Mini, models: vec!["Mac1,1".into(), "Mac1,2".into()] },
            Machines { id: "laptops".into(), shape: Shape::Laptop, models: vec!["Mac1,1".into(), "Mac3,1".into()] },
        ];
        let mut left_out = Vec::new();
        let rows = with_later(&built, later, &mut left_out);
        let c = |m: &str| rows.iter().find(|r| r.models.iter().any(|x| x == m)).map(|r| r.shape);
        assert_eq!((c("Mac1,1"), c("Mac1,2"), c("Mac3,1")), (Some(Shape::Mini), Some(Shape::Mini), Some(Shape::Laptop)));
        assert_eq!(left_out.len(), 1, "{left_out:?}");
        check_machines(&rows).unwrap();
    }

    #[test]
    fn a_signed_later_copy_may_bring_a_new_machine() {
        let mut doc: Value = serde_json::from_str(BUILT_IN).unwrap();
        doc["rev"] = (built().rev + 1).into();
        doc["expires"] = (crate::clock::now_secs() + 3600).into();
        doc["machines"].as_array_mut().unwrap().push(serde_json::json!({ "id": "later", "shape": "studio", "models": ["Mac99,1"] }));
        let (taken, _) = weigh(&doc.to_string(), crate::clock::now_secs(), built()).unwrap();
        let taken = taken.unwrap();
        assert_eq!(taken.shape_of("Mac99,1"), Some(Shape::Studio));
        assert_eq!(taken.shape_of("Mac16,10"), Some(Shape::Mini));
    }
}
