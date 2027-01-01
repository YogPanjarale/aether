//! Hardware items: `device`, `board` and `packet` (SPEC.md 3.8–3.10).
//!
//! The parser checks only the shape. Offsets, overlaps, access rules,
//! wire types and scales are checked later (`E0703`, `E0203`).

use super::Parser;
use crate::ast::*;
use crate::token::{Keyword as K, TokenKind as T};

const ACCESS_MODES: &str = "an access mode: `read`, `write`, `read_write` or `write_only`";

impl<'a> Parser<'a> {
    /// An access word. With `required`, its absence is an error; without,
    /// only a word that isn't an access mode is.
    fn parse_access(&mut self, required: bool) -> Option<Access> {
        if let T::Ident(word) = self.peek() {
            if let Some(access) = Access::from_word(word) {
                self.bump();
                return Some(access);
            }
            self.error_expected(ACCESS_MODES);
            return None;
        }
        if required {
            self.error_expected(ACCESS_MODES);
        }
        None
    }

    pub(super) fn parse_device(&mut self) -> ItemKind {
        let name = self.header(|p| {
            p.bump();
            p.ident("a device name")
        });
        let mut regs = Vec::new();
        self.member_list(|p| match p.peek() {
            T::Keyword(K::Reg) => match p.parse_register() {
                Some(r) => {
                    regs.push(r);
                    true
                }
                None => false,
            },
            T::Ident(w) if w == "irq" => {
                let span = p.peek_span();
                p.error(
                    "E0190",
                    "interrupts are not supported yet",
                    span,
                    "interrupt line",
                    Some("interrupts are planned for a later version"),
                );
                false
            }
            _ => {
                p.error_expected("`reg`");
                false
            }
        });
        match name {
            Some(name) => ItemKind::Device { name, regs },
            None => ItemKind::Error,
        }
    }

    /// `reg SR @ 0x00: UInt32 read { field … }`
    fn parse_register(&mut self) -> Option<Register> {
        let start = self.bump().span;
        let name = self.ident("a register name")?;
        if !self.expect(&T::At) {
            return None;
        }
        let offset = self.parse_expr();
        if !self.expect(&T::Colon) {
            return None;
        }
        let ty = self.parse_type();
        let access = self.parse_access(true)?;
        let mut fields = Vec::new();
        if self.at(&T::LBrace) {
            self.member_list(|p| {
                if !p.at_kw(K::Field) {
                    p.error_expected("`field`");
                    return false;
                }
                match p.parse_reg_field() {
                    Some(f) => {
                        fields.push(f);
                        true
                    }
                    None => false,
                }
            });
        }
        Some(Register {
            name,
            offset,
            ty,
            access,
            fields,
            span: start.to(self.prev_span),
        })
    }

    /// `field sq1: UInt8 range 0..19 @ 0..5 [access]`
    fn parse_reg_field(&mut self) -> Option<RegField> {
        let start = self.bump().span;
        let name = self.ident("a field name")?;
        if !self.expect(&T::Colon) {
            return None;
        }
        let ty = self.parse_type();
        if !self.expect(&T::At) {
            return None;
        }
        let bits = self.parse_range_or_expr();
        let errors = self.errors.len();
        let access = self.parse_access(false);
        if self.errors.len() > errors {
            return None;
        }
        Some(RegField {
            name,
            ty,
            bits,
            access,
            span: start.to(self.prev_span),
        })
    }

    pub(super) fn parse_board(&mut self) -> ItemKind {
        let name = self.header(|p| {
            p.bump();
            p.ident("a board name")
        });
        let mut members = Vec::new();
        self.member_list(|p| {
            if matches!(p.peek(), T::Ident(w) if w == "retained") && matches!(p.nth(1), T::Ident(_)) {
                let span = p.peek_span();
                p.error(
                    "E0190",
                    "retained memory is not supported yet",
                    span,
                    "retained region",
                    Some("battery-backed memory regions are planned for a later version"),
                );
                return false;
            }
            let Some(name) = p.ident("a peripheral or setting name") else {
                return false;
            };
            if p.eat(&T::Eq) {
                let value = p.parse_expr();
                members.push(BoardMember::Setting { name, value });
                return true;
            }
            if !p.at(&T::Colon) {
                p.error_expected("`:` or `=`");
                return false;
            }
            p.bump();
            let ty = p.parse_type();
            let address = if p.eat(&T::At) { Some(p.parse_expr()) } else { None };
            members.push(BoardMember::Peripheral { name, ty, address });
            true
        });
        match name {
            Some(name) => ItemKind::Board { name, members },
            None => ItemKind::Error,
        }
    }

    pub(super) fn parse_packet(&mut self) -> ItemKind {
        let name = self.header(|p| {
            p.bump();
            let name = p.ident("a packet name");
            p.reject_generics("packets");
            name
        });
        let mut fields = Vec::new();
        self.member_list(|p| {
            let Some(name) = p.ident("a field name") else {
                return false;
            };
            if !p.expect(&T::Colon) {
                return false;
            }
            let ty = p.parse_type();
            let wire = if p.eat_kw(K::As) {
                Some(p.parse_type())
            } else {
                None
            };
            let per = if matches!(p.peek(), T::Ident(w) if w == "per") {
                let span = p.peek_span();
                p.bump();
                if wire.is_none() {
                    p.error(
                        "E0101",
                        "`per` needs a wire type",
                        span,
                        "scale without a wire type",
                        Some("write the wire type first: `temp: Celsius as Int16 per 0.01 degC`"),
                    );
                    return false;
                }
                Some(p.parse_expr())
            } else {
                None
            };
            fields.push(PacketField { name, ty, wire, per });
            true
        });
        match name {
            Some(name) => ItemKind::Packet { name, fields },
            None => ItemKind::Error,
        }
    }
}
