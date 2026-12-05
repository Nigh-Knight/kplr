---
name: kplr
description: Evidence-led storage management for mobile and terminal users
colors:
  ground: "#000000"
  surface: "#111315"
  raised: "#191c20"
  line: "#30353a"
  text: "#f3f4f5"
  muted: "#abb2b9"
  rail: "#252142"
  rail-selected: "#48406e"
  mint: "#a7e8c5"
  mint-ink: "#122b20"
  amber: "#efc982"
  red: "#f3a6a6"
  focus: "#c0b3ff"
typography:
  body:
    fontFamily: 'system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif'
    fontSize: "16px"
    lineHeight: 1.55
  headline:
    fontSize: "clamp(1.8rem, 3vw, 2.25rem)"
    fontWeight: 700
    lineHeight: 1.2
    letterSpacing: "-0.035em"
rounded:
  control: "9px"
  field: "7px"
components:
  button-primary:
    backgroundColor: "{colors.mint}"
    textColor: "{colors.mint-ink}"
    rounded: "{rounded.control}"
    padding: ".65rem 1rem"
---

# kplr design system

## Overview

Friendly, restrained storage management, built around a familiar library rather than a novelty desktop or decorative dashboard. These are implementation choices within the user's delegated OLED-black, restrained-retro, elementary-XFCE-inspired brief, not a new brand direction awaiting approval. Source of truth: `web/styles.css`, `web/icons/ui.svg`, `docs/PWA-DESIGN.md`, and `crates/kplr-cli/TUI-DESIGN.md`.

State and recovery evidence stay next to actions. Unknown is an honest state; successful upload is never framed as permission to delete an original. No personal imagery, thumbnails, or paid generated assets are used.

## Colors

True black is the main ground. Violet distinguishes navigation; mint identifies positive primary actions. Amber carries uncertainty/degradation; pale red carries failure. Status always includes words, not color alone. Body and secondary text passed the automated contrast checks in tested rendered views.

## Typography

System fonts reduce loading cost and feel at home on the user's device. Headings use modest negative tracking and balanced wrapping. Body copy is limited to 70ch where appropriate. Tabular sizes/counts use tabular numerals; monospace is reserved for diagnostics rather than decorative technical styling.

## Layout

A 216px desktop rail becomes 184px at 900px and bottom navigation at 680px. Main content is capped at 1280px. Small screens use 20px inline padding, reduced to 16px below 360px. The session bar wraps on very narrow screens instead of hiding actions. Tested widths: 320, 390, 768, 1440px. Library rows wrap status beneath the filename on mobile; details and upload use scrollable native dialogs.

## Elevation & Depth

Mostly flat surfaces and one-pixel dividers. Dialogs use `0 18px 70px #000b` and a dark backdrop to establish protected focus. No decorative blur or gradients.

## Shapes

Controls have 9px corners; fields 7px; dialog corners 15px desktop/13px mobile. Authored folder/document icons use a consistent stroke and restrained violet/mint fills. Listings do not expose file content for decoration.

## Components

- Primary button: mint, dark text, explicit action label.
- Navigation: icon plus text and a selected background, with `aria-current`.
- File row: generic document icon, name, size/protection metadata, point-in-time health text.
- Evidence notice: timestamped state and consequence, not a provider-ping success badge.
- Dialog: accessible title, native focus containment, close control, visible progress/errors, opener-focus restoration.
- Input: visible label, high-contrast border, themed caret/placeholder and focus ring.
- Motion: one 180ms sheet entrance; disabled under reduced motion.
- TUI: consistent five-tab navigation, contextual actions, explicit status, relationship links, narrow-terminal safeguards, feature-detected Kitty keys and standard fallback.

## Do's and Don'ts

Keep credentials in memory or explicitly selected private config, never web storage. Show staleness and simulated durability. Use textContent for user metadata. Preserve touch targets, keyboard navigation, reduced motion, and narrow layouts. Do not generate previews, hide recovery warnings, or invent green provider/backup claims. Do not call a generic offline shell an offline file library.
