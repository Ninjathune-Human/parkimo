# Parkimo

![Parkimo, étude de capacité de stationnement](docs/banniere.png)

**Ouvrir · Open**

- **[Parkimo Surface](https://ninjathune-human.github.io/parkimo/?type=surface)** : parking de surface · surface car park
- **[Parkimo Structure](https://ninjathune-human.github.io/parkimo/?type=silo)** : parking en ouvrage, silo · multi-storey car park
- **[Parkimo Pente](https://ninjathune-human.github.io/parkimo/?type=pente)** : parc en plateaux sur un terrain en pente · decked car park on a hillside
- **[Squelette de la structure](https://ninjathune-human.github.io/parkimo/squelette/?3d)** : prototype de conception par les voies, vue 3D · lane-skeleton prototype, 3D view

## Français

**Pitch.** Étude de capacité de stationnement en temps réel, dans l'esprit de TestFit, adaptée aux règles françaises : on dessine une parcelle, on glisse une poignée, le plan se recalcule en quelques millisecondes (places, allées, PMR, IRVE, plantations, circulation, estimation).

**Principes.**
- Le parc se règle partie par partie (voies, rampes, poteaux, escaliers…) : toucher une partie sur le plan ou en 3D ouvre ses réglages.
- Moteur en Rust compilé en WebAssembly, interface en un seul fichier `index.html` : rien à installer, PC, iPad et iPhone, tactile et stylet.
- Un pipeline unique, rejoué à chaque geste : reculs, obstacles, places en bordure, rangées au cœur optimisées, îlots plantés, accès et circulation.
- Normes françaises (NF P 91-100, NF P 91-120), places droites ou en épis (Neufert), parking de surface, sur un à trois niveaux reliés entre eux et à la voie par des rampes, en ouvrage, hors sol ou enterré (rampes, poteaux, niveaux), ou en plateaux dans la pente (coupe cotée, terre, hauteur), fond de carte, cadastre et relief IGN (courbes de niveau, places trop en pente), vue 3D posée sur le terrain, en maquette ou au trait, exports DXF, tableur et maquette IFC.
- Les types de parc se comparent sur la même parcelle ; sur un versant, un parc en ouvrage reçoit la voie à l'étage qui convient, avec sa rampe choisie selon la terre, le mur et la hauteur.
- Assistant optionnel : on décrit une modification, un modèle Claude l'applique avec votre propre clé d'API.
- Les calculs restent dans le navigateur.

**Pour aller plus loin.** [Documentation technique](docs/documentation.md) · [Charte des principes](docs/2026-11-13-charte-des-principes.md)

**Licence.** Tous droits réservés (voir [LICENSE](LICENSE)) : code publié pour consultation, utilisation libre de l'application publiée, toute autre réutilisation sur autorisation écrite. Dépendances Rust (`geo`, `serde`, `serde_json`) sous MIT ou Apache-2.0 ; données IGN selon les conditions de l'IGN.

## English

**Pitch.** Real-time parking capacity study in the spirit of TestFit, tuned for French rules: draw a plot, drag a handle, and the plan is recomputed in milliseconds (stalls, aisles, accessible bays, EV charging, planting, traffic flow, cost estimate).

**Principles.**
- The car park is set up part by part (lanes, ramps, columns, stairs…): tap a part on the plan or in 3D to open its settings.
- Rust engine compiled to WebAssembly, interface in a single `index.html`: nothing to install, works on PC, iPad and iPhone, touch and stylus.
- One pipeline replayed on every gesture: setbacks, obstacles, perimeter stalls, optimised inner rows, planted islands, access and circulation.
- French standards (NF P 91-100, NF P 91-120), perpendicular or angled stalls (Neufert), surface, on one to three levels linked to each other and to the road by ramps, multi-storey above or below ground (ramps, columns, levels), or hillside decks (dimensioned section, earthworks, height), IGN basemap, cadastre and terrain (contour lines, stalls on too steep a slope), 3D view set on the terrain, as a scale model or a line drawing, DXF, spreadsheet and IFC export.
- Car park types are compared on the same plot; on a hillside, a multi-storey car park meets the road at the right level, with its ramp chosen for the least earthworks, retaining wall and height.
- Optional assistant: describe a change and a Claude model applies it, using your own API key.
- All computation stays in the browser.

**Learn more.** [Technical documentation](docs/documentation.md) (in French) · [Principles charter](docs/2026-11-13-charte-des-principes.md) (in French)

**Licence.** All rights reserved (see [LICENSE](LICENSE)): code published for viewing, free use of the hosted application, any other reuse by written permission. Rust dependencies (`geo`, `serde`, `serde_json`) under MIT or Apache-2.0; IGN data under IGN's terms.
