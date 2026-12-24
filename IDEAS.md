# North Pole Arcade — Toy Ideas Backlog

Small, tactile, festive WebGL2 toys built on the shared minimal-dependency Rust + WebAssembly `engine` crate (`crates/engine`). Every toy pairs a **dead-simple interaction mechanism** (1–4 taps or a single gesture) with **juicy, slightly chaotic simulation physics**.

---

## Live Toys

### 0. Elf Bowling (`toys/elf-bowling`) — *Live*
- **Interaction:** 4-tap golf-style timing meter (Position → Direction → Spin → Power).
- **Simulation:** Rigid-body Skid → Hook → Roll ball physics, capsule-capsule elf pins, curved ice lanes, 3D launch ramps, downhill mogul heightfields, and an Olympic ski jump chasm across 6 North Pole alleys.

### 2. Santa's Chimney Drop (`toys/chimney-drop`) — *Live (Vertical 1)*
- **Interaction:** 1-button tap to drop a gift as Santa's sleigh sweeps back and forth over a snowy low-poly village; a bombsight arc previews the drop and turns green on a clean swish.
- **Simulation:** Inherited sleigh momentum, steady breezes and shifting gusts (telegraphed by streaking snow, drifting chimney smoke and swinging weathervanes), and tumbling gifts with spin + Coulomb friction that slide off snowy pitched roofs, rattle off chimney rims, and boing off snowmen and striped awnings. Deliveries light up each house, chain a combo multiplier, and score Swish / Bank Shot / Trick Shot bonuses.
- **Courses:** Calm Suburbia → Steep Alpine Roofs → Blustery Chimney Alley → Supersonic Reindeer Blitz (procedurally generated streets, 3-star ratings, per-course best scores).
- **Future ideas:** Hold-to-charge heavy gifts, chimney-hopping cats that swat gifts away, moving targets (carolers with open sacks), and a zen endless-street mode.

### 3. Penguin Curling (`toys/penguin-curling`) — *Live (Vertical 1)*
- **Interaction:** 2-tap delivery (Aim → Weight) with a live curling path preview, then rapid tapping while the penguin slides to sweep the ice ahead of it. A curl toggle flips the handle left/right.
- **Simulation:** Belly-sliding penguin "stones" with curl that bites hardest as they slow, elastic multi-stone caroms with spin transfer, and a dynamic ice grid — sweeping polishes a slick lane that cuts friction, straightens the curl, and stays fast for the next few stones before refreezing. Grumpy snowmen guard the house (and squat on the button) in later ends until somebody bowls them out the back.
- **Modes:** Solo vs a CPU skip (Rookie or Champion) that plans by playing candidate shots out on a fork of the real simulation, or 2-player hot-seat. Four ends of four stones each with proper curling scoring, last-stone hammer, hog line, and an extra end to break ties.
- **Future ideas:** Sleigh-bell stones with jingling collisions, free-guard-zone rule, sweeping the rival's stone past the tee line, online play, and a skins/tournament ladder.

### 4. The Great Yeti Heist (`toys/yeti-heist`) — *Live (Vertical 3 — Downhill Getaway)*
- **Interaction:** One button. HOLD to dive (heavy), RELEASE to soar (light). Dive down the slopes for speed, let go up the far side to take off, then dive back onto the next downslope.
- **Simulation:** A sled on a smooth procedural snow slope: slope-following momentum with real take-offs where the hill curves away, a dive that nearly triples gravity, and landings judged by how the sled meets the snow — *Slick* (dived onto a downslope after real air: keep all your speed plus a kick that grows with hang time, loot multiplier up), *Bump* (floated into a hill: some speed lost), *Belly flop* (dived onto the flat: multiplier down) or *Wipeout* (dived into an uphill face: speed gone, a third of the sack spilled). The snow is colour-coded (mint = slick, rose = wipeout) and a landing marker shows where a dive started now would come down.
- **Loop:** The yeti has swiped Santa's sack and the alarm has shaken an avalanche loose. Presents only score once they are banked at a yeti stash cave; whatever is still in the sack when the avalanche wins is lost. Every cave holds the avalanche up for a breath, then it comes back faster. Hills, rollers, cliffs, kickers and frozen lakes mix in as the legs get longer.
- **Debug:** `?demo` lets an autopilot play (attract mode); `?demo=coast` never dives.
- **Future ideas:** Daily seeded mountain, ghost of your best run, elf snowmobile patrols, unlockable sleds.

---

## In Progress

### 1. Snowball Siege — Gingerbread Forts (`toys/snowball-siege`) — *In Progress (Vertical 1)*
- **Interaction:** 2-tap catapult launcher (Elevation Angle → Tension Power) with high-contrast 3D trajectory preview and optional mid-flight Ornament Bomb detonation.
- **Simulation:** 2D planar rigid-body OBB/circle physics rendered in chunky low-poly 3D — toppling gingerbread walls, shattering glacial ice blocks, chain-reaction Ornament Keg blasts, and heckling garrison elves tumbling out of collapsing forts.
- **Future ideas:** Wind gusts, bouncy candy-cane trampolines, split-shot Triple Snowball ammo, multi-fort campaign scoring, and elf counter-taunts.

---

## Backlog

### 4. Overloaded Sleigh (3D Gift Stacker)
- **Interaction:** 1-tap drop from a gently swinging candy-cane crane.
- **Simulation:** Full 3D center-of-mass balance, friction, and rocking sleigh suspension as you stack oddly proportioned gifts, heavy fruitcakes, and wobbly snowmen higher and higher while surviving wind gusts—until greed triggers a slow-motion avalanche collapse.
