//! What a model is asked to answer with, made in one place: each answer is a type that says its own shape
//! ([`Shaped`]), built from the few kinds of field a model fills in, every one of them required and nothing else
//! allowed; the numbered lists it answers from; and the line that asks it for JSON.
#![expect(clippy::disallowed_macros, reason = "the model's answer shapes")]
use super::*;

/// An answer a model gives as JSON, and the shape it is held to, which a service that can be held to one is given.
pub(in crate::tower) trait Shaped: serde::de::DeserializeOwned {
    fn shape() -> Value;
}

/// Ask `model` and read its answer as `T`. Err says why there is none.
pub(in crate::tower) async fn ask_for<T: Shaped>(model: &dyn Model, prompt: String) -> Result<T, String> {
    ask_json(model, prompt, Some(T::shape())).await
}

/// How a question ends that a model answers with JSON: this, then the JSON's form.
pub(in crate::tower) const REPLY_WITH: &str = "Reply with one line of JSON and nothing else:";

/// An answer of these fields, every one of them required and no other allowed.
pub(in crate::tower) fn object(fields: &[(&str, Value)]) -> Value {
    let properties: serde_json::Map<String, Value> = fields.iter().map(|(name, shape)| (name.to_string(), shape.clone())).collect();
    json!({ "type": "object", "properties": properties, "required": fields.iter().map(|(name, _)| *name).collect::<Vec<_>>(), "additionalProperties": false })
}
/// The number something is listed under, or null.
pub(in crate::tower) fn number() -> Value {
    json!({ "type": ["integer", "null"] })
}
/// The numbers things are listed under, none or several.
pub(in crate::tower) fn numbers() -> Value {
    json!({ "type": "array", "items": { "type": "integer" } })
}
/// Words.
pub(in crate::tower) fn text() -> Value {
    json!({ "type": "string" })
}
/// Words, or null.
pub(in crate::tower) fn words_or_null() -> Value {
    json!({ "type": ["string", "null"] })
}
/// Up to `most` pieces of words.
pub(in crate::tower) fn texts(most: usize) -> Value {
    json!({ "type": "array", "items": { "type": "string" }, "maxItems": most })
}
/// True or false.
pub(in crate::tower) fn flag() -> Value {
    json!({ "type": "boolean" })
}
/// One of these words.
pub(in crate::tower) fn one_of(words: &[String]) -> Value {
    json!({ "type": "string", "enum": words })
}
/// This shape, or null.
pub(in crate::tower) fn or_null(shape: Value) -> Value {
    json!({ "anyOf": [shape, { "type": "null" }] })
}

/// Each item under its number, from one, as the model is shown a list it answers with numbers from.
pub(in crate::tower) fn numbered<S: std::fmt::Display>(items: impl IntoIterator<Item = S>) -> Vec<String> {
    items.into_iter().enumerate().map(|(i, item)| format!("{}. {item}", i + 1)).collect()
}
/// The same, one to a line.
pub(in crate::tower) fn numbered_lines<S: std::fmt::Display>(items: impl IntoIterator<Item = S>) -> String {
    numbered(items).join("\n")
}

/// He was asked something and has said more: does that answer it, and with which of the numbered `choices`?
/// Every such question is put the same way; what differs is said here.
pub(in crate::tower) struct Followup<'a> {
    /// What he wanted and what he was asked, ending where the choices begin.
    pub(in crate::tower) before: String,
    pub(in crate::tower) choices: Vec<String>,
    /// What he says now.
    pub(in crate::tower) said: &'a str,
    /// What the answer is to say, after "and if so": "with which project".
    pub(in crate::tower) which: &'a str,
    /// What an answer names, and how it may be said.
    pub(in crate::tower) names: &'a str,
    /// What else makes his words a new message and not an answer, and when that holds even so (from ", even
    /// when"), if anything.
    pub(in crate::tower) new_message: &'a str,
    pub(in crate::tower) even: &'a str,
    /// The JSON's form, and what its fields mean.
    pub(in crate::tower) form: &'a str,
    pub(in crate::tower) fields: &'a str,
}

impl Followup<'_> {
    /// The question put to the model.
    pub(in crate::tower) fn question(&self) -> String {
        format!(
            "{before}\n{choices}\n\n\
             The user now says: \"{said}\"\n\n\
             Does that answer the question, and if so {which}? An answer does little more than name {names}. \
             Anything that {new_message} is a new message and not an answer{even}.\n\
             {REPLY_WITH} {form}\n\
             {fields}",
            before = self.before,
            choices = numbered_lines(&self.choices),
            said = self.said,
            which = self.which,
            names = self.names,
            new_message = self.new_message,
            even = self.even,
            form = self.form,
            fields = self.fields,
        )
    }
}

/// A model's answer that picks one of a numbered list, or none.
#[derive(Deserialize)]
pub(in crate::tower) struct Picked {
    pub(in crate::tower) number: Option<usize>,
}
impl Shaped for Picked {
    fn shape() -> Value {
        object(&[("number", number())])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answers_shape_requires_every_field_and_allows_no_other() {
        assert_eq!(
            object(&[("to", numbers()), ("all", flag())]),
            json!({ "type": "object", "properties": { "to": { "type": "array", "items": { "type": "integer" } }, "all": { "type": "boolean" } }, "required": ["to", "all"], "additionalProperties": false })
        );
        assert_eq!(numbered(["shop", "garden"]), ["1. shop", "2. garden"]);
    }
}
