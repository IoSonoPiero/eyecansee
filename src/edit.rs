//! The image editor (issue #53), without the interface: the document being edited (`doc`) and its
//! undo history (`history`), the objects under the mouse (`geom`), the objects drawn (`render`), what they take from the photo (`photo`),
//! the copy saved (`save`), the size changed (`resize`), a pasted piece turned and sized (`patch`),
//! the angle of an object and its turn handle (`turn`), how wide a text's letters are (`text_size`),
//! how large a copy other programs can paste (`clip_limit`), the filters on a part of the photo
//! (`filter`), the speech bubbles (`bubble`), the files it does not open, animated or with several
//! pages (`animated`),
//! the copies of an object (`dup`). The image itself is changed only when saving.

pub mod animated;
pub mod bubble;
pub mod clip_limit;
pub mod doc;
pub mod dup;
pub mod filter;
pub mod geom;
pub mod history;
pub mod layers;
pub mod patch;
pub mod photo;
pub mod render;
pub mod resize;
pub mod save;
pub mod text_size;
pub mod turn;
