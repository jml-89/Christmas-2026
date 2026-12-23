# North Pole Arcade — Toy Ideas Backlog

Small, tactile, festive WebGL2 toys built on the shared minimal-dependency Rust + WebAssembly `engine` crate (`crates/engine`). Every toy pairs a **dead-simple interaction mechanism** (1–4 taps or a single gesture) with **juicy, slightly chaotic simulation physics**.

---

## Live Toys

### 0. Elf Bowling (`toys/elf-bowling`) — *Live*
- **Interaction:** 4-tap golf-style timing meter (Position → Direction → Spin → Power).
- **Simulation:** Rigid-body Skid → Hook → Roll ball physics, capsule-capsule elf pins, curved ice lanes, 3D launch ramps, downhill mogul heightfields, and an Olympic ski jump chasm across 6 North Pole alleys.

---

## In Progress

### 1. Snowball Siege — Gingerbread Forts (`toys/snowball-siege`) — *In Progress (Vertical 1)*
- **Interaction:** 2-tap catapult launcher (Elevation Angle → Tension Power) with high-contrast 3D trajectory preview and optional mid-flight Ornament Bomb detonation.
- **Simulation:** 2D planar rigid-body OBB/circle physics rendered in chunky low-poly 3D — toppling gingerbread walls, shattering glacial ice blocks, chain-reaction Ornament Keg blasts, and heckling garrison elves tumbling out of collapsing forts.
- **Future ideas:** Wind gusts, bouncy candy-cane trampolines, split-shot Triple Snowball ammo, multi-fort campaign scoring, and elf counter-taunts.

---

## Backlog

### 2. Santa's Chimney Drop
- **Interaction:** 1-button (tap or hold-to-drop) as Santa's sleigh glides smoothly over a snowy low-poly Victorian village skyline.
- **Simulation:** Inherited sleigh momentum, shifting wind gusts (telegraphed by blowing snow and spinning weathervanes), and tumbling 3D gift boxes that ricochet off pitched roofs, bounce off awnings/snowmen, or swish straight down smoking brick chimneys—lighting up each house's windows with combo multipliers.
- **Course ideas:** Calm Suburbia → Steep Alpine Roofs (bank shots) → Blustery Chimney Alley → Supersonic Reindeer Blitz.

### 3. Penguin / Sleigh-Bell Curling
- **Interaction:** 2-tap (aim + weight) followed by rapid tapping while sliding to sweep the ice ahead of your stone.
- **Simulation:** Multi-stone elastic caroms, curl spin, and dynamic ice friction—sweeping melts a slick path right ahead of the stone to extend its glide or straighten its curl, setting up dramatic takeouts knocking rival stones and grumpy snowmen out of the glowing ice house.

### 4. Overloaded Sleigh (3D Gift Stacker)
- **Interaction:** 1-tap drop from a gently swinging candy-cane crane.
- **Simulation:** Full 3D center-of-mass balance, friction, and rocking sleigh suspension as you stack oddly proportioned gifts, heavy fruitcakes, and wobbly snowmen higher and higher while surviving wind gusts—until greed triggers a slow-motion avalanche collapse.
