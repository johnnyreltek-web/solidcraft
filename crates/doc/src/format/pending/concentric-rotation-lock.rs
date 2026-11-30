//! Concentric mates with locked rotation keep the existing Slider kind and angular offset.
//! Existing mates retain their stored kind and movement. No fields or old values are rewritten.
//! The previous release warns about the newer format and keeps unknown data; its solver can
//! still place these mates because Slider and the constraint tag are existing fields.
