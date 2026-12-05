# kplr — definitive material-interface direction

Status: design specification, not a completed reskin. Replaces the initial minimalist visual direction. Product behavior and data-safety boundaries remain unchanged. The product and PWA are named **kplr**, always lowercase; “Kepler” was a voice-transcription error.

## Core aesthetic

A carefully engineered, early-2000s personal archive: sculpted graphite housing, brushed pewter faceplates, deep recessed controls, warm paper records and physical elementary icons. AFTER's portholes, brushed-metal field, CD-player assembly and torn-paper tracklists establish the material contrast; 2Advanced v2 (2001) supplies deliberate panel divisions and compact hierarchy; z2rMC's work sets the texture/detail ambition. The user's sculpted metallic menu reference adds substantial rounded rims and inset control wells; the narrow Jcxkinum reference adds a graphite grid, raised lettering and tight directional shadows. These references shape the whole construction, not just a sidebar. Do not reproduce their typography illegibility, ornamental machinery, logos, people, content, or proprietary imagery.

## Reference evidence

- AFTER: https://after.band/ inspected in a browser. The linked https://x.com/thinkingcorbin/status/2128614208065396811 video was retrieved and the entire 47.6-second timeline inspected as frames at two-second intervals. Contact sheets live in ignored `.impeccable/review/reference-after-sequence-*.jpg`. This is frame-based inspection, not a claim of continuous playback/audio review.
- Web Design Museum: https://www.webdesignmuseum.org/flash-websites/2advanced-studios-v2-2001 inspected visually. Depthcore/Metalheart remain user-supplied direction references, not independently inspected examples in this pass.
- https://duckwithsunglasses.com/portfolio/ inspected visually; the z2rMC X feed was not fully inspected. Its texture quality is a target, not permission to copy wallpapers.
- User image 1: `/tmp/pi-clipboard-2860b14d-b86e-4811-863b-7233ec8e0577.png`: sculpted asymmetric surround, raised silver rims, deep charcoal slots, knurled/rounded control elements and strong contact shadows.
- User image 2: `/tmp/pi-clipboard-7e72eb66-e7ab-4162-8945-578d13e6455a.png`: narrow graphite title plate, fine square grid, bright dimensional wordmark, compact highlights/shadows. Low-resolution reference; do not invent unseen micro-detail.

## Direction contract

**THESIS:** A personal archive with weight and construction, not modern minimalism with a texture filter. Structural seams explain which controls belong together; one clear reading path survives without decoration.

**OWN-WORLD:** Graphite frame, satin pewter plates, warm-grey records, muted-gold indexing, deep-teal selection. Rounded machined rims around inset wells. Actual Elementary GTK Dark X NG assets. Neuropol X for identity/major titles; licensed technical body face. One consistent upper-left light source.

**STORY:** Connect storage, see the library and its current evidence, choose a file, verify or recover. Confidentiality, redundancy and recoverability remain separate facts. Materials reinforce hierarchy, never manufacture health or imply safe deletion.

**FIRST VIEWPORT:** A shallow metal identity plate; one clearly bounded Library command plate; a dedicated search well; a short evidence strip; a physical record tray; four labeled porthole navigation controls. Header, actions, search and metadata have separate alignment zones. No decorative hero displaces files.

**FORM:** User-pinned whole-interface material world. Standard semantic buttons, links, inputs and dialogs underneath physical artwork. No simulated desktop, draggable machinery, or ornamental slider behavior. First user screenshot supplies depth; the second supplies compact wordmark relief. Code-led implementation with authored material assets; no arbitrary alternate visual world.

**FINISH:** unreviewed and undocumented is unfinished; this build ends with the finish review, the verdict, DESIGN.md, and every shipping raster carrying its provenance

## Material and lighting system

### Palette

| Role | Target | Use |
|---|---|---|
| Graphite housing | `#24292B` | App ground and outer frame, never pure black |
| Recess | `#191F21` | Input/control cavities; enough separation from housing |
| Charcoal plate | `#343C3F` | File-case bodies and dark controls |
| Pewter shadow | `#697375` | Metal's shadow-facing edge |
| Brushed pewter | `#9DA6A5` | Main header/command plate |
| Lit metal edge | `#C7CECA` | Narrow upper-left highlight, not broad white gloss |
| Primary light text | `#E1DED3` | Readable labels on dark surfaces |
| Secondary light text | `#B9C2BF` | Secondary information on dark surfaces |
| Printed dark ink | `#252C2D` | Text on metal/paper; no bright text on silver |
| Warm record stock | `#C9C0AA` | Limited plain-file label/paper surfaces |
| Paper shadow | `#B2A48A` | Edge/tooth and shallow folds, not text fading |
| Muted gold | `#BC9C61` | Index tabs and small tactile accents |
| Deep teal | `#315C5A` | Selected controls; text stays light |
| Warning amber | `#E5B96E` | Degraded state with explicit words |
| Fault red | `#E6A69A` | Unrecoverable/error with explicit words |
| Focus outline | `#96CDC4` | 2–3px solid outline, never a glow |

These are design targets. Verify rendered contrast after texture compositing: normal text at least 4.5:1, large text and essential boundaries at least 3:1. No pure-black backgrounds or pure-white text. Existing icon pixels are preserved, not recolored to force palette compliance.

### Construction and light

Light comes from upper left, approximately 10:30 and 35 degrees above the surface. Every rim, stamp and shadow obeys it. A broad low-intensity reflection establishes a plate's slight crown; no glossy plastic white strip. Shadows fall downward/right. Depth has three levels, not dozens:

1. **Housing:** continuous dark frame, fine matte/anodized grain. Nearly flat at page scale.
2. **Plate/record:** 1px upper edge, 1–2px shadow lip and small offset contact shadow. File rows remain distinct physical pieces without floating far above the tray.
3. **Control well/porthole:** rounded raised rim, narrow dark seam, visibly recessed center. This is the strongest relief and is reserved for interactive controls/navigation.

Starting shadow recipe for a raised plate: `0 1px 0 rgb(214 224 218 / 22%) inset`, `0 -1px 0 rgb(21 27 29 / 55%) inset`, `0 2px 2px rgb(15 20 22 / 28%)`, `0 7px 12px rgb(15 20 22 / 20%)`. Recess: `inset 0 2px 4px rgb(12 17 19 / 65%)`, plus a narrow lower reflected edge. Tune against the authored textures rather than stacking more CSS shadows. No zero-offset colored halo.

Corner vocabulary: housing 14–18px, panel plates 7–10px, records 4–6px, portholes circular. Convex outer corners lead into a concave well. Use corner fasteners only at plausible panel joins; not rivets on every row. Decorative hardware is noninteractive and absent from the accessibility tree.

### Texture production contract

Use original licensed/self-authored texture assets, not reference-site crops, CSS random noise, generic grunge or a uniform grain overlay.

- **Metal:** directional horizontal brushing with varied interrupted strands, finest visible at 1 device pixel, broader low-frequency variation beneath. Avoid mathematically perfect repeating stripes, visible tiling, or moiré during scroll. A 1024×512 master at 2× source resolution, two crops, and localized edge masks are sufficient starting assets. Reflection belongs to each panel's lighting layer, not baked identically into every tile.
- **Graphite:** fine nonuniform satin grain, low contrast, no carbon-fiber cliché. The second supplied image's square grid can appear only in the wordmark plate at low contrast; it must not spread behind every label.
- **Paper:** compressed fibers and faint uneven tone, with a thicker/darker edge and almost-flat center. Decorative fibers remain under roughly 3% luminance modulation where text sits. Do not yellow every file into a treasure map.
- **Wear:** hand-placed edge polish, short hairline scratches and shallow abrasions on separate masks. No uniform dirt filter. Degraded records use a few more edge abrasions and a worn amber index tab, never scratched-out filenames or unreadable evidence.
- **Scale:** texture strength decreases with component size. A 48px control needs a few readable edge cues, not the entire 1024px texture shrunk into noise.
- **Budget:** target less than 350 KiB compressed for the shared texture set and less than 120 KiB for selected icon sources; measure final payload. Static textures, no animated filters/fullscreen canvas/WebGL. Keep all assets same-origin; no third-party runtime requests.

## Typography and the kplr wordmark

### Identity

The literal text is **kplr**, not KPLR and not Kepler. Use Neuropol X's actual lowercase glyphs. The reference's mechanical confidence comes from the type, spacing and relief—not replacing letters with locks or inventing a spaceship emblem.

Main identity: Neuropol X Regular or Bold, approximately 36–40px on a 390px phone, 42–48px desktop. Keep a level baseline and optically adjust pairs rather than aggressive tracking. Give the `p` descender room. Set the mark in solid pewter with a narrow light-facing edge and a 1–2px downward dark relief shadow. No gradient-filled/rainbow chrome text, bevel that closes counters, long extrusion or outer glow. Seat it in a recessed charcoal nameplate with a small machined rim, echoing the second supplied reference.

Major section titles: Neuropol X Regular, 25–28px mobile, 28–32px desktop. Body, filenames and controls: proposed Rajdhani Medium 16–17px, SemiBold for actions and filenames, 1.35–1.45 line height. It supplies condensed geometric/technical character without forcing wide display lettering into long filenames. Use Michroma only for occasional short section/tab labels at 12–13px. Orbitron is an optional substitute for that supporting role, not a fourth simultaneous type family. Never use any of these display faces for paragraphs.

### Licensing gate

Official source: https://typodermicfonts.com/neuropol-x/ and the linked font history. The current listed family uses Regular, Semi-Bold and Bold; **Medium is not a listed weight**. Do not invent a font file or synthesize a fake weight. The regular style's free desktop permission is not permission to redistribute/embed the font in an open-source PWA. A valid web-embedding license/file, and confirmation of distribution terms, are needed before shipping Neuropol X through `@font-face`. No purchase was made. A separately permitted outlined static wordmark may be possible under desktop terms, but that does not solve the major-title webfont requirement and must be checked first. No silent substitute for the mandated hero face. Supporting fonts must also be self-hosted with their license notices.

## Full Library screen

### Mobile, 390×844 reference viewport

The user sees a compact working archive, not a promotional heading above a sparse list. Main gutters 14–16px. One shared left alignment for title, search and records. Bottom navigation reserves its own 84–92px plus safe-area inset; content never scrolls under it.

1. **Identity plate, about 68–76px:** lowercase kplr nameplate left, short actual session state right, explicit Lock control. The metal plate spans the width with a dark lower seam. Status may wrap at 320px; the wordmark never crushes the controls. No false power light that looks like verified provider health.
2. **Library command plate, about 100–116px:** `Library` on its own title baseline. Second, aligned command row contains `Add files` and `Refresh`; count occupies a clearly separated end cell or next line. This meets the request for grouping while giving title/actions distinct space. No subtitle wedged between a label and its input. Primary action is a raised teal-inset metal button with the actual elementary add icon, 48px touch height. Use ordinary button behavior, not a fake lever.
3. **Search assembly, about 76px including label:** visible `Search library` label above a full-width 48–52px recessed input. Actual shaded elementary magnifier occupies a fixed 32px slot at left. Input text has its own padding/space; count, status, warning and helper copy never live inside the input. Clear appears only with a query and has its own accessible target.
4. **Evidence strip, variable 40–64px:** a recessed warm-grey/charcoal strip directly beneath search. Actual timestamp and `Development storage`, `Connection unavailable`, or the relevant recoverability warning. It can expand for essential error text; do not cram it into a single unreadable line. The permanent keep-originals reminder stays concise; detailed explanation is available in file evidence/Recovery.
5. **Record tray:** a single dark inset well containing physical record plates with 7–9px gaps. Not an infinite grid of oversized modern cards. Each row is normally 100–124px tall, expanding for wrapped names or errors. Roughly three informative rows fit in a representative first viewport; the exact count depends on real names and evidence, not a forced visual trick.
6. **Porthole dock:** four equal labeled destinations, Library / Connections / Jobs / Recovery. Circular raised rim about 46–50px, 28–32px actual elementary icon inside, all within a 72–80px minimum target. Labels remain visible below. Selected state is a visibly seated/inset teal center and strong text, not a neon ring. On desktop the same construction becomes a vertical set of inset plates/portholes, not a second unrelated navigation language.

### Record anatomy

Left: a 44–48px file object, using the supplied generic file/type artwork; never actual user-content thumbnails. Center/right: filename up to two lines, 16–17px semibold, then size and protection text. A final evidence line carries recoverability wording and last-check timestamp. A trailing disclosure affordance is visually quiet; the entire record is one primary target. Do not nest buttons in that button. Secondary actions appear on the file detail surface or in a separately accessible action group.

**Normal unencrypted record:** warm-grey paper label seated on a thin dark plate, compressed fibers only at edges, neutral dark ink. Explicit `Not encrypted` text. No imagery-based inference about sensitivity. A single-copy policy says `Single copy`; it must not look resilient because the paper is undamaged.

**Encrypted record:** a shallow charcoal metal case with a narrow seam and actual elementary padlock attached to the icon area. Filename is a clean inset label, not engraved across busy grain. Explicit `Encrypted` plus independent redundancy text. A sealed appearance communicates confidentiality only; it is not a green verification badge. No wax seal on every encrypted item: a padlocked case is clearer and works with the chosen icons.

**Degraded record:** same underlying encrypted/plain material, plus a worn amber index tab, a small warning icon, lightly scuffed corners and explicit `Degraded at last check`. Show available piece counts only where the existing verification evidence provides them; do not invent counts from a ping or stale aggregate. `Verify stored file`/corrective guidance is the next action in the detail view. Wear is a status treatment, not a claim the actual plaintext is damaged. Fresh verification changes the treatment accordingly.

**Unverified/stale:** neutral indexed plate with `Not yet verified` or `Verification is over a day old`; do not show healthy sheen or degrade it as if loss were established. **Unrecoverable:** clearly named fault, red/ochre index and retain-originals guidance; no comic broken-file illustration.

### Opening a record

The row depresses 1px, then a connected detail tray opens over 160–220ms. No theatrical safe-door animation or artificial decryption wait. On mobile use the existing accessible dialog/scrollable sheet behavior; on wide desktop a side detail region can preserve list context. Present filename, protection, size, placement, exact recovery evidence, then Recover/Verify actions. Rename and provider move follow as explicit secondary tasks. Keep focus management, Escape and screen-reader labels. Materials frame real content; they never replace it.

### Porthole imagery and AFTER's living scenes

The porthole recess can contain an original low-contrast abstract scene behind the real icon: archive shelves for Library, braided/linked paths for Connections, restrained gear/work scene for Jobs, a warm return-path scene for Recovery. These are decorative and never provider/file previews. First implementation can use still scenes; active Jobs may gain a short mechanical motion only during actual work. No perpetual four-video dock. Reduced-motion and low-power users get the identical static frame. No scene is shipped until authored or licensed; do not crop AFTER's footage.

### Desktop adaptation

At wide widths use a 208–232px sculpted navigation strip and a bounded main archive tray. Wordmark remains on a shallow top plate, not a huge hero. The main command plate may place Library and its actions in aligned zones on one row because sufficient width exists; the search stays a separate assembly. Records become denser rows, and details can occupy a 320–380px adjacent panel. Preserve the same materials, light and evidence order; do not stretch a phone frame across a monitor.

## Cross-section use of the new references

- **Library:** tactile records, real magnifier, clearly divided command/search/evidence areas. Enough depth to feel constructed; no minimalist flat fallback.
- **Connections:** strongest use of the first screenshot's stacked recessed metallic bays. Each provider is a labeled plate with actual last-read/unknown/auth state and affected files. Decorative connector cues do not imply verified independence or live connectivity.
- **Jobs:** a physical work-order surface with durable phase labels and real timestamps. Pressable Run/Retry controls; no invented moving gauges or background execution claim.
- **Recovery:** the clearest AFTER paper/metal contrast: paper-like instructions seated in a metal tray, separated recovery-kit and catalog-copy sections, explicit secret warnings. No QR decoration, wax-seal success, or suggestion that exporting a kit proves it was saved.

## Deliberate reference echoes

| Reference element | kplr expression | Boundary |
|---|---|---|
| AFTER brushed metal | Shallow crowned header/command plates | Original textures, not cropped artwork |
| AFTER circular portholes | Four labeled navigation wells | Fixed touch targets, no mystery hotspots |
| AFTER living miniatures | Quiet original scenes under icons | No user-content previews; motion optional/bounded |
| AFTER physical CD player | Coherent mechanical rim/control assembly | Not a literal music player or spinning-disc health meter |
| AFTER paper tracklist | Record labels and Recovery instructions | No unreadable tears through content |
| AFTER magnifier | Real supplied elementary search icon | Conventional search input, not a custom pointer |
| 2Advanced v2 | Structural panels, consistent alignment, compact density | No tiny Flash-era type, preloaders or HUD clutter |
| z2rMC material craft | Authored directional grain, fibers, localized wear | No copied wallpaper or generic noise filter |
| Supplied sculpted menu | Deep wells, convex rims, stacked provider bays | No tubes, humanoid mascot, cables or fake sliders |
| Supplied title strip | Compact graphite-grid nameplate and embossed kplr | Original lowercase mark, no copied logo or flat text fallback |

## Icon asset status

Selected **Elementary GTK Dark X NG** after direct comparison of all six downloaded variants. Imported unmodified subset: `assets/icons/elementary-dark-x/`, 56 PNGs covering 22 roles, 115,178 bytes, source dimensions and SHA-256 in `manifest.json`, original AUTHORS/CONTRIBUTORS/index.theme plus GPLv2 COPYING. Warm folded-gold folders pair with cool metal; common dimensional magnifier/gears/lock/file icons remain coherent. No generic line icons. The heraldic security badge is omitted in favor of a neutral lock.

The subset is not yet served by the current build. Integration must preserve GPL notices, include authorized source assets, extend the explicit build/bundle/service-worker allowlists, and test no arbitrary content is cached. This does not relicense the MIT application. Font and third-party distribution rights are not silently assumed.

## Avoided deliberately

- Flat minimalism or a modern dashboard wearing a noise layer: fails the requested physical construction.
- Pure black/white palette: the latest brief overrides the initial OLED-black request.
- Glassmorphism, neon bloom, rainbow chrome and HUD marks: unrelated to the restrained mechanical/archival language.
- iOS6 plastic gloss or dominant fake leather stitching: the material is satin metal, graphite and compressed paper.
- Tiny cursive labels from the first reference: preserve craft, replace unreadability.
- Obscure sliders/knobs as ordinary navigation: false affordances burden actual file work.
- Random symbols, superhero/mascot imagery or meaningless fasteners: noise without product purpose.
- Uniform wear on everything: makes states indistinguishable and cheapens the materials.
- Synthetic health lights/counts: prevents texture from disguising incomplete operational evidence.
- External fonts/assets at runtime, paid purchases, borrowed reference-site graphics: privacy, performance and licensing boundaries.

## Implementation acceptance

Lowercase branding is a safe immediate correction, but the material reskin is unfinished until implemented and visually reviewed. Keep existing actual Core operations and browser failure-state tests. Add tests for material navigation, long filenames, text zoom, light/dark type contrast against textures, keyboard focus, reduced motion, offline shell and 320/390/768/1440 layouts. Mobile targets at least 44px, preferably 48px; labels never rely on color, texture or icon alone. No permanent content cache or credential storage. Rendered screenshots must show genuinely sculpted control wells and authored material surfaces—not just gradients around the old layout. Update DESIGN.md from the built replacement only after that review.
