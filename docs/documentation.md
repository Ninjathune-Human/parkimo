# Parkimo : documentation technique

[Retour au README](../README.md)

**[Ouvrir l'application](https://ninjathune-human.github.io/parkimo/)**

Étude de capacité de stationnement en temps réel, dans l'esprit de TestFit, adaptée aux règles françaises.
Moteur en Rust compilé en WebAssembly, interface en un seul fichier `index.html` (PC, iPad, iPhone, tactile et stylet).

## Ce que fait le moteur

Un pipeline unique, rejoué à chaque mouvement de poignée :

1. **Parcelle et reculs par limite** : chaque arête a son propre recul (`setbacks[i]`), calculé comme ensemble des points à moins de *s<sub>i</sub>* de l'arête.
2. **Obstacles** : servitudes, bâtiments (avec trottoir), espaces verts imposés sont soustraits. Résultat : la zone stationnable **B**.
3. **Places en bordure** : on longe chaque bord de B, droit ou courbe, en posant des places perpendiculaires au bord local. Les angles saillants sont dégagés par une longueur calculée (`d·cot(β/2)` et zone de manœuvre pour les angles aigus).
4. **Anneau de circulation** : B érodée de la profondeur de place. Toute chaussée plus étroite que l'allée (pointes en impasse dans les angles aigus, effilements) est retirée par une ouverture morphologique, sauf l'aire de manœuvre devant les places ; les angles saillants de la chaussée sont arrondis.
5. **Rangées doubles au cœur** : B érodée de (place + allée), remplie de rangées dos à dos. L'optimiseur teste l'orientation (directions des limites et balayage tous les 3°) et le décalage de la trame (pas de 0,25 m), puis affine autour des meilleures solutions : environ 4 000 à 5 000 variantes par calcul.
6. **Découpe exacte** : îlots plantés répartis régulièrement et alignés sur les deux demi-rangées, îlots d'extrémité, allées transversales là où le concepteur a tracé une traverse (plus aucune coupure automatique).
   Tout espace résiduel de la zone stationnable (angles, têtes de rangée en biais, interstices entre places) devient un espace planté, réuni aux îlots d'extrémité et de bordure : même teinte, calque Îlots plantés, calque AutoCAD `PRJ_ILOTS`. Pour faciliter la giration, tous les angles saillants tournés vers la chaussée sont arrondis au rayon de 1 m (moins si les côtés sont courts), la chaussée reprenant l'arrondi ; là où l'on tourne d'une voie dans l'autre en gardant l'espace planté à l'intérieur du virage, dans le sens de la circulation (allée à double sens, ou sens uniques qui s'enchaînent), le rayon passe à 3 m (moins si les côtés sont courts : la moitié d'un côté qui finit sur un autre arrondi, presque tout le côté sinon ; une bordure courbe faite de petits segments compte d'un seul tenant tant qu'elle garde sa direction à 30° près). Les sens de circulation n'étant connus qu'en fin de calcul, ces rayons sont tracés après l'analyse de la circulation, qui reste celle de la chaussée aux arrondis de 1 m ; les filets et décrochés de quelques centimètres laissés par les opérations booléennes (rangées légèrement en biais) sont résorbés avant ; un angle contre une place reste vif, si bien que les bandes plantées entre deux places sont rectangulaires.
7. **Accès et connectivité** : rasterisation de la voirie à 0,5 m et propagation depuis les accès ; toute place sans accès est retirée et signalée.
   Entrée de parking : de chaque côté de l'accès, là où il débouche sur l'allée, un arrondi de 3 m de rayon facilite la giration ; les places en bordure sont repoussées au-delà de ce rayon.
8. **PMR et IRVE** : places PMR de 3,30 m exactement, par groupes au plus près de l'entrée du bâtiment : un groupe prend la place de places ordinaires consécutives d'une rangée (3 PMR pour 4 places de 2,50 m, 2 PMR pour 3 places de 2,40 ou 2,30 m) et le reste de la rangée est redistribué à égalité à ses autres places, jamais sous leur largeur ; places IRVE pré-équipées (gaines, 20 %) marquées, dont au moins une PMR, et parmi elles les places équipées d'une borne (1 par tranche de 20 places), la PMR d'abord, repérées par un point au fond de la place.
9. **Circulation et signalisation horizontale** : voir ci-dessous.

Temps de calcul mesurés (WebAssembly, Chromium) : 2 à 12 ms en mode direct pendant un glisser, 12 à 40 ms pour l'optimisation complète au relâchement. Le retrait des pointes et l'analyse de circulation ne sont faits qu'au relâchement.

## Circulation et signalisation horizontale

Le moteur reconstitue le fonctionnement du parking du point de vue de l'automobiliste, puis peint les flèches au sol (`src/circulation.rs`).

1. **Réseau des voies** : la chaussée (anneau, allées, allées transversales, accès) est tramée à 0,5 m ; une transformée en distance exacte donne la largeur locale, un amincissement donne les axes. Les axes forment un graphe de carrefours, d'impasses et d'accès ; les éperons d'angle sont élagués.
2. **Logique de circulation** : on entre par un accès, on parcourt les allées pour trouver une place, on ressort par un accès. Une voie d'au moins 5,00 m est à **double sens** (NF P 91-120 ; 5,50 m en NF P 91-100). Une impasse, ou un passage obligé comme un accès unique, reste à double sens même étroit : il faut pouvoir en ressortir (signalé dans le bilan). Les autres voies étroites passent à **sens unique**, orientées pour que chaque voie soit atteignable depuis la rue et que l'on puisse toujours regagner la rue (orientation fortement connexe), en tournant de préférence dans le sens anti-horaire, comme sur un giratoire. Avec plusieurs accès étroits, certains deviennent des entrées et d'autres des sorties.
3. **Flèches au sol** : flèche **double** sur une voie à double sens (une flèche par file, circulation à droite), flèche **simple** au centre d'une voie à sens unique. Une seule flèche (ou une seule paire en double sens) par artère, au centre de l'arête du squelette, décalée au besoin sur une partie droite ; une flèche n'est posée que sur une partie droite, entièrement dans la chaussée, sans chevaucher une autre.

Avec les allées de 6,00 m par défaut, tout le parking est à double sens. Régler l'allée sous 5,00 m dans Voies produit un plan à sens unique.

**Squelette des voies** (Voies, « Régler voie par voie ») : les axes du réseau s'affichent sur le plan, en double trait pour une voie à double sens, en trait simple fléché pour une voie à sens unique. Au milieu de chaque voie (d'un carrefour au suivant), une pastille porte deux boutons : le **sens de parcours**, que l'on inverse d'un toucher sur une voie à sens unique, et le **nombre de voies** (2 ⇄ 1). Quand des voies parallèles sont proches, la pastille glisse un peu le long de la voie ; trop courte à l'écran, une voie n'en a pas (zoomer). Le choix est enregistré dans le projet (annuler, rétablir, export) par un repère que le moteur recale à chaque calcul sur le milieu de la voie, avec son sens de parcours. Les sens uniques imposés sont orientés avant ceux des voies étroites, du plus ancien au plus récent, avec la même règle de connexité : un sens unique, ou un sens de parcours, qui couperait la circulation (impasse, passage obligé) est refusé et le plan reste inchangé. Une voie étroite sans consigne prolonge de préférence le sens d'une voie alignée.

**Estimation des travaux** (bouton Estimer) : montant global au ratio, d'après le nombre de places du plan et un barème de parkings de surface de la métropole niçoise (€ HT par place, travaux seuls puis avec études et maîtrise d'œuvre) : 20 à 50 places 2 300 à 3 800 € (2 700 à 4 400 €) ; 50 à 150 : 2 000 à 3 200 € (2 350 à 3 700 €) ; 150 à 300 : 1 800 à 2 800 € (2 100 à 3 250 €) ; 300 à 600 : 1 600 à 2 500 € (1 850 à 2 900 €) ; 600 à 1 000 : 1 500 à 2 300 € (1 750 à 2 650 €). La tranche est celle qui contient le nombre de places (à 50 places, la tranche inférieure) ; hors barème, la tranche extrême s'applique. Les ratios sont modifiables dans le menu (le barème est enregistré dans le navigateur, hors projet ; « Barème d'origine » le rétablit). Le montant se met à jour à chaque calcul. Estimation d'avant-projet, hors foncier et aléas de site.

**Traverses** (menu Ajouter, affichées avec le squelette des voies) : un segment tracé par le concepteur coupe les rangées en allées transversales à la largeur de l'allée. On déplace ses deux extrémités (poignées rondes), et la croix, au milieu, la supprime. Les créneaux retirés suivent la traverse rangée par rangée ; une traverse parallèle aux rangées n'en coupe aucune. Elles sont enregistrées dans le projet (annuler, rétablir). Le réglage « Rangée continue maximale » n'existe plus.

**Squelette des noues** (Espaces plantés, « Régler noue par noue ») : une barre symbolique s'affiche dans l'axe de chaque noue, avec une pastille en son milieu. Un toucher sur la pastille (croix) **supprime** la noue : son figuré disparaît, la rangée se referme (les deux demi-rangées se touchent), les rangées au-dessus se rapprochent d'autant et de nouvelles places prennent la place libérée, pour garder un maximum de places. La suppression vaut pour toute la rangée (tous ses tronçons). La noue n'est plus exportée en DXF. La barre devient alors **rouge** et reste visible dans le squelette ; la pastille (flèche de retour) la **rétablit**. Le choix est enregistré dans le projet (annuler, rétablir) par un repère (`noue_off`, milieu de l'axe) que le moteur recale à chaque calcul sur la noue qu'il touche (`noues_off` en sortie).

**Largeur voie en sens unique** (5,00 m par défaut : places à 90°, NF P 91-100) : une voie passée à sens unique prend cette largeur.
- Allée entre deux rangées : elle se resserre et les rangées voisines s'en rapprochent chacune de la moitié de l'écart ; la trame (orientation, décalage) reste celle du plan optimisé, puis glisse d'au plus 2 m pour tirer parti de la place libérée.
- Côté droit de l'anneau perpendiculaire aux rangées : le cœur avance, les rangées s'allongent.
- Côté droit de l'anneau parallèle aux rangées, en bord de trame : la trame se cale pour que la rangée la plus proche affleure la voie resserrée.
- Tronçon oblique ou courbe, allée transversale, raccord : la voie passe à sens unique sans changer de largeur.

Calque **Sens de circulation** dans la couche Projet ; à l'export, bloc `SIG_FLECHE` sur le calque `PRJ_SIGNALISATION`.

## Interface

- **Parties du parc** (colonne de gauche) : projet et type d'étude (Surface, Structure, Pente), nombre de places et conformité, puis la liste des parties du parc, chacune avec un résumé. La liste dépend du type : un parc en pente n'a ni rangées ni espaces plantés, un parc en structure a ses niveaux, rampes, poteaux, escaliers, façades et contrôle d'accès. L'œil masque ou montre la partie, sur le plan comme en 3D.
- **Réglages** : le nom d'une partie, ou la partie elle-même touchée sur le plan ou en 3D, ouvre ses réglages dans un panneau, toujours en haut à droite, relié à elle par un trait. Il ne montre que ce qui sert au type d'étude en cours ; la partie choisie passe en bleu sur la vue. Dans `web/app.html`, chaque bloc de réglage dit où il sert (`data-ou="type:partie …"`) ; la liste est dans `web/js/20-parties.js`.
- **Barre du bas** : **Ajouter** (accès, bâtiment, espaces, traverse, escalier…), **Giration**, annuler et rétablir, puis la vue : **Plan**, **3D** et, pour un parc en pente, **Coupe**. **Estimer** et **Exporter** ferment la colonne.
- **Téléphone** : la liste devient une ligne de pastilles au-dessus de la barre, les réglages une feuille en bas de l'écran ; Estimer et Exporter rejoignent la barre.
- **Limites de la parcelle** : au survol d'un bord (ou en le touchant sur tablette), deux boutons apparaissent en son milieu, alignés sur le segment : **+** ajoute un sommet, **arc** arrondit le segment ou le redresse. Un segment arrondi est un vrai arc de cercle (flèche mémorisée en fraction de la corde) : on règle la courbure en glissant la poignée située au-delà de son sommet, et l'arc suit le déplacement des sommets. Seul le moteur et l'export DXF reçoivent un contour discrétisé (un côté tous les 4° environ). Ajouter un sommet sur un arc le coupe en deux arcs du même cercle. Les mêmes boutons, la même poignée (visible tant que l'objet est sélectionné ; un clic dans le vide ou Échap désélectionne et masque poignées et boutons) et les mêmes arcs valent pour les segments des servitudes, des espaces verts imposés et des bassins (la flèche est portée par le sommet : `[x, y, k]`). Le long d'une courbe, les places périphériques sont des trapèzes : un seul trait, porté par la normale locale de la limite, sépare deux places voisines, sans interstice ni chevauchement. Quand la limite est bombée (les places se resserrent vers l'allée), le fond s'élargit pour que l'entrée de chaque place garde au moins la largeur demandée.
- **Ombrage** (Arbres, et « Ombrières » dans Espaces plantés) : le contrôle mesure l'ombre portée sur la superficie du parc (places, voies et cheminements) par les houppiers à maturité, dont le diamètre se règle, et par les ombrières. « Ombrières » couvre chaque rangée intérieure d'une ombrière photovoltaïque et retire ses arbres. La ligne Conformité donne la part à l'ombre face à la moitié exigée (code de l'urbanisme, L. 111-19-1) et la part d'ombrières face à la loi APER (moitié, ou 17,5 % complétés par des arbres).
- **Bassin de rétention** (menu Ajouter ; traits fins et peu contrastés, comme les noues) : zone verte en creux, sans stationnement, éditable comme un espace vert (sommets, arcs, déplacement). Il se représente en topographie : haut de talus (trait fort, le contour du polygone), pied de talus (trait fin, fond plus sombre) à 3 × la hauteur du haut de talus (talus 3 pour 1, réduit si le bassin est étroit) et barbules du haut vers le bas, alternativement longues et courtes. La hauteur se règle dans Bassin (1,50 m par défaut). Une bande de verdure d'accès et d'entretien de 2 m (réglable, « Verdure autour du bassin ») entoure le haut de talus : aucune place n'y est tracée. Export DXF : calques `PRJ_BASSIN_TALUS_HAUT` et `PRJ_BASSIN_TALUS_BAS` (sans barbules).
- **Entrée des bâtiments** : chaque bâtiment porte une entrée (barre sur son pourtour, largeur réglée dans Bâtiments, cheminement à travers le trottoir). Devant l'entrée, un couloir libre de la largeur de l'entrée est réservé : ni place de stationnement ni espace vert n'y est tracé (profondeur : trottoir, plus la profondeur de place si le périmètre est activé). Un avertissement s'affiche si une servitude ou un espace vert posé par l'utilisateur l'obstrue. Le reste de place le long de la limite est réparti à égalité de part et d'autre du couloir (même jeu des deux côtés, sans perdre de place), et les espaces verts qui le bordent ne reçoivent jamais d'arrondi de giration. Glissez sa poignée le long du contour pour la placer ; par défaut, elle est sur l'arête la plus proche du premier accès véhicules. Elle suit le bâtiment qu'on déplace, tourne ou redimensionne, et sert de cible aux places PMR.
- **Bouton de cadrage et échelle** en haut à droite (en bas à droite sur téléphone et sur la carte).
- **Saisie** : sur iPad, les champs de nombre ouvrent le grand clavier sur ses chiffres (iPadOS réduit les claviers `numeric` et `decimal` à une palette flottante) ; ailleurs, le clavier de chiffres. Le nombre de niveaux a ses boutons moins et plus.

## Fond de carte IGN

**Définir la zone de projet**, en tête du panneau tant que l'exemple est affiché, puis dans le menu du projet : recherche d'un lieu (adresse, commune, lieu-dit, référence cadastrale comme `06088000KY0116` ou `06088 KY 116`, coordonnées GPS), puis choix du terrain sur la carte, de deux façons :

- **Parcelles** : toucher une parcelle l'ajoute ou la retire ; les parcelles choisies sont réunies.
- **Tracé** : chaque toucher pose un sommet, aimanté au sommet de parcelle voisin ; un sommet se glisse, et se retire si on le touche.

La consigne du moment est en bleu au-dessus de la barre ; elle laisse place au nombre de parcelles et à la surface. La zone importée suit le terrain avec 80 m d'abords, et ses quatre coins se glissent. **Étudier ce terrain** importe le fond et ouvre l'étude. Rouverte par « Changer la zone », la carte montre le terrain à l'étude : sans rien y toucher, elle ne met à jour que le fond.

Sur la carte comme sur le plan, le cadastre est tracé fin et ses numéros écrits petits ; le nom de chaque commune est posé dans sa partie visible. À partir du niveau 16,6, les parcelles sont lues au fil de la carte par carreaux de 500 m (WFS) ; en deçà, ce sont les tuiles de l'IGN. Les communes viennent d'ADMIN EXPRESS (petite échelle).

- La photo aérienne (ORTHOIMAGERY.ORTHOPHOTOS, jusqu'au niveau 19, environ 0,2 m par pixel) est assemblée puis **découpée au rectangle** : seule cette image est conservée.
- Les données cadastrales du Parcellaire Express (WFS, pagination par 1 000 objets) sont converties dans le repère local du plan et forment des **couches**. Chaque élément affichable ou masquable d'une couche est un **calque**, avec son interrupteur : parcelles, numéros, feuilles et sections, limites communales.
- **Occupation du sol**, calculée en Rust dans l'emprise : le bâti (cadastre) et la voirie (domaine non cadastré : l'emprise moins les parcelles), en polygones.
- **Relief** : altitudes du LiDAR HD de l'IGN, ou du RGE ALTI là où le LiDAR HD manque (Martinique, Guyane, Mayotte, quelques secteurs de métropole). Le calque **Courbes de niveau** les trace, avec une équidistance de 0,25 à 5 m selon le dénivelé et l'altitude inscrite sur les courbes maîtresses. Voir « Relief et pente des places ».
- Sur le plan, toucher une parcelle voisine puis **Étudier** en fait la parcelle d'étude ; **Ajouter à l'étude** la réunit à la précédente (union calculée en Rust).
- Le fond est enregistré dans le navigateur (IndexedDB) et revient au rechargement.

Services utilisés (Géoplateforme, sans clé) : `data.geopf.fr/wmts`, `data.geopf.fr/wms-r/wms` (relief), `data.geopf.fr/wfs/ows`, `data.geopf.fr/geocodage/search`.
Une page publiée sur claude.ai ne peut pas joindre ces services : le fond de carte fonctionne avec `dist/index.html`, en local ou sur GitHub Pages.

## Vue 3D

Bouton **3D**, sous l'assistant, pour les trois types d'étude. C'est une vue du plan, pas un second modèle : elle se redessine à chaque calcul. Seule la position d'un parc en pente s'y règle, par le même trait rouge que sur le plan. Ajouter, Modifier et Giration attendent le retour au plan, qui se retrouve tel quel.

- **Rendus** : *Maquette* (plâtre pour ce qui est construit, graphite pour ce qui roule, seules les places adaptées et de recharge en couleur), *Trait* (dessin de CAO à lignes cachées, sans ombre, trois épaisseurs) et *Photo* (la maquette posée sur la photo aérienne, quand il y en a une). Le choix est gardé.
- **Projection** : axonométrie, sans point de fuite ; les parallèles le restent et les longueurs se comparent.
- **Terrain** : relief de l'IGN jusqu'à 45 m autour de l'étude, avec les routes ; les calques Courbes de niveau, Bâti, Parcelles, Véhicules et Arbres y agissent.
- **Surface** : posée sur sa plate-forme, à la cote et à la pente réglées, avec les murs, garde-corps et rampes entre ses niveaux et depuis la voie ; bâtiments et ombrières restent d'aplomb.
- **Silo** : posé sur sa plate-forme, à la cote réglée, avec la fouille et le remblai que cela suppose. En demi-niveaux, chaque demi-plateau est à sa hauteur, avec ses façades, ses poteaux et ses demi-rampes ; les plateaux inclinés sont montrés en niveaux plans.
- **Pente** : aux altitudes calculées, avec dalles inclinées, poutres, poteaux et semelles, mur sous la route, route élargie, rampe et sol creusé.
- **Niveaux** : les boutons du plan effacent ce qui est au-dessus du niveau choisi ; *Éclaté* écarte les niveaux à la verticale jusqu'à les montrer tous en entier.
- **Gestes** : un doigt ou la souris tourne, deux doigts ou le clic droit déplacent, pincement ou molette pour zoomer, flèches et + / − au clavier.

Représentation seulement : hauteur des bâtiments du projet (7 m), des bâtiments existants quand la BD TOPO ne la donne pas (6 m), des arbres et des ombrières. three.js 0.187.0 est chargé par jsDelivr à la première ouverture ; le reste de l'application n'en dépend pas.

## Surface en niveaux

Partie **Plate-forme**, « Niveaux » (`src/terrasses.rs`). Il faut le relief.

- **Murs** : droits, le long des courbes de niveau (perpendiculaires à la pente moyenne du terrain).
- **Rampe** : droite, à double sens, 5,50 m entre murs (NF P 91-100, § 3.3), logée dans un décroché du mur : sa tête s'ouvre de plain-pied sur le niveau haut, son pied sur le niveau bas. Pente la plus forte réglable dans la partie **Rampes**, 18 % au plus, raccords de 10 m en sommet et 15 m en pied (§ 3.4). Si chaque niveau a déjà son entrée, le mur est continu et il n'y a pas de rampe.
- **Paliers** : à chaque bout, sans place et larges d'au moins 13 m, pour qu'une voiture y fasse demi-tour. Un test fait prendre la rampe à la Peugeot 3008, sans reprise, depuis les voies et vers elles.
- **Implantation** : cherchée en comptant les places de chaque plan. Se choisissent la position du mur (à 4 m près autour d'un partage égal de la pente), le sens de la descente, la place de la rampe et, de chaque côté du mur, des places ou une voie. Une rampe qui se présente face à l'entrée vaut deux places de plus ; un niveau sans place est refusé.
- **Cotes** : *Équilibré* donne à chaque niveau sa cote moyenne, puis rapproche deux niveaux trop écartés pour leur rampe, la terre restant équilibrée sur l'ensemble. *Entrée* cale le niveau de l'entrée sur la voie. *Imposé* prend les cotes saisies ; un champ vidé s'équilibre. Une rampe devenue trop raide est un écart de conformité.
- **Places adaptées** : au niveau de l'entrée ou du bâtiment, jamais de l'autre côté d'une rampe.
- **Pendant un glisser**, murs et rampes restent en place ; ils sont cherchés à nouveau au relâchement.
- **Limites du calcul** : murs verticaux et droits, sans talus ; l'escalier et le garde-corps sont signalés, pas dimensionnés.
- **Exports** : AutoCAD, murs et hauteurs dans `STR_MUR`, rampe et altitudes de ses bouts dans `PRJ_RAMPES`, une cote par niveau dans `PRJ_PLATEFORME` ; tableur, cote et places de chaque niveau, mur, rampe.

## Comparer les types de parc

Première ligne de la liste, **Comparer** (`src/comparatif.rs`, `web/js/21-comparatif.js`). Sur la même parcelle et avec les réglages du projet : Surface sur un, deux et trois niveaux, Structure hors sol et enterrée, Pente. Toucher une ligne fait du projet ce parc-là ; le choix s'annule comme un geste.

- **Places** : celles du plan complet, contrôle des virages compris.
- **Terre** : déblai et remblai de la plate-forme, plus la fouille d'un parc enterré (emprise, parois comprises, sur toute sa profondeur). Sans relief, elle n'est pas donnée.
- **Mur** : terre retenue par le plus haut des murs, en limite, entre niveaux, le long d'une rampe d'accès ou autour d'un sous-sol, comme si aucun talus ne l'adoucissait.
- **Hauteur** : du plus haut plancher au sol fini, ou au point le plus bas du terrain pour un parc posé sur la pente ; elle n'a pas d'objet pour un parc de surface ou enterré.
- **En rouge, ce qui reste à résoudre** : une voie que rien ne rejoint, la surface prise aux parcelles voisines, les écarts de conformité. Un parc qui n'entre pas dans la parcelle est montré comme tel.
- Structure et Enterré prennent le nombre de niveaux réglé, deux au moins. Pas de coût : le barème ne vaut que pour un parc de surface.
- Le tableur reprend le comparatif une fois calculé.

## Rampe d'accès

Partie **Rampes** (`src/acces.rs`). Quand la voie est trop haute ou trop basse pour que la première entrée rattrape l'écart avant l'allée, une rampe la relie à la plate-forme, à l'intérieur de la parcelle. Elle est proposée d'office ; l'interrupteur la retire, et l'écart redevient signalé.

- **Tracé** : une droite depuis la limite, un virage au besoin, une droite, puis un palier sans place sur le niveau desservi. À double sens : 5,50 m entre murs en ligne droite, 3,50 m pour la voie intérieure et 3,00 m pour l'autre en courbe, rayon extérieur de la voie intérieure de 8,50 m (NF P 91-100, § 3.3).
- **Profil** : 5 % au plus sur les 4 premiers mètres, puis la pente réglée, 18 % au plus, raccords de 10 m en sommet et 15 m en pied (§ 3.4). En courbe, la pente se mesure dans l'axe de la voie intérieure : la rampe y est plus douce en son axe.
- **Implantation** : cherchée en comptant les places, pour plusieurs directions, longueurs de droite, côtés d'arrivée et découpages en niveaux. Quand la longueur manque, le niveau se rapproche de la voie ; 250 m³ de terre en plus valent une place (hypothèse). Une cote imposée est tenue si la rampe y arrive ; sinon la pente dépasse 18 % et la conformité le signale.
- **Le long de la limite** : un reste de moins de 8 m entre la rampe et la limite suit la rampe au lieu du niveau, sans mur de ce côté.
- **Exports** : AutoCAD, murs et hauteurs dans `STR_MUR`, contour, axe et altitudes des bouts dans `PRJ_RAMPES` ; tableur, longueur, pente, mur.
- **Limites du calcul** : la première entrée seulement ; murs verticaux, sans talus ; mur, garde-corps et cheminement piéton depuis la voie sont signalés, pas dimensionnés.

## Places atteintes par une voiture

Une place n'est comptée que si l'allée devant elle est reliée à une entrée. Avec des murs, cela ne suffit pas (`src/roulage.rs`) : une voiture de référence (Peugeot 3008) part de la voie et avance, roues droites ou braquées, sans traverser un mur ni une place ; les places qu'elle n'atteint pas sont retirées et le plan le dit. Le trajet inverse sert à sortir. Pour des voies à sens unique de moins de 5 m, seuls leur largeur et leurs raccords sont contrôlés ici ; les virages le sont par le simulateur de giration.

Au bout d'une pointe de la parcelle, l'entrée se prolonge jusqu'à l'allée, tout droit ou en biais, au lieu d'en toucher un coin.

## Relief et pente des places

Le plan est calculé à plat ; le relief l'observe sans le modifier. Un parc de surface est nivelé : sa **plate-forme** est un plan horizontal ou en pente douce, dont la cote et la pente se règlent (voir plus bas). Pour un parc accessible au public, le contrôle de conformité compare la pente des places sur cette plate-forme à trois limites : 5 % dans l'axe de la place et 7,5 % pour sa plus grande pente (NF P 91-100, § 3.4), 2 % pour une place adaptée (arrêté du 20/04/2017, art. 3). Le calque **Places trop en pente** (partie Plate-forme) les marque sur le plan. Au-dessous de 1 % (NF P 91-100, § 3.4), l'écoulement des eaux est à justifier. Pour un parc en ouvrage, dont les places sont sur des planchers, seul le dénivelé du terrain sous la dalle est signalé.

- Les altitudes sont lues sur la grille même du service (WGS84G, niveau 17 pour le LiDAR HD, 15 pour le RGE ALTI). Demandées sur une autre grille, elles reviennent en marches d'escalier et faussent les pentes.
- 1 024 nœuds par côté au plus : environ 1 m entre nœuds jusqu'à 800 m d'emprise, 2 m jusqu'à 1,6 km.
- Au-delà de 2,50 m entre nœuds (RGE ALTI, très grande emprise), les places ne sont pas jugées : comparé au LiDAR HD sur quatre sites, le verdict à 5 % changeait pour 6 à 29 % des places. Les courbes et la pente moyenne restent.
- Export DXF : une polyligne par courbe, à son altitude (code 38), utilisable pour un modèle de terrain.

## Habillage

Présentation du plan, sans effet sur le calcul, dans les parties **Véhicules** et **Arbres**.

- **Véhicules** : un curseur règle la part des places occupées (0 à 100 %), sur le plan comme en 3D. Tant qu'il n'est pas touché, le plan est vide et la 3D remplit sept places sur dix. Six gabarits vus de dessus, tirés au hasard selon leur fréquence : citadine, compacte, berline, break, SUV, utilitaire. Teintes du parc automobile, entrée en marche avant le plus souvent, léger décalage dans la place ; un véhicule ne déborde jamais de sa place.
- **Arbres** : une essence pour tout le plan (feuillu, pin parasol, olivier, palmier, conifère) ou un mélange, dans les îlots plantés et, en quinconce, dans les espaces verts imposés. Rotation et taille légèrement variées.
- **Nouveau tirage** redistribue véhicules et essences. Le tirage est stable : il ne change pas d'un affichage à l'autre.

Les symboles ont une seule source, `src/symbols.json` (générée par `tools/symbols.py`) : l'application les dessine et l'export DXF les insère comme blocs AutoCAD du même dessin.

## Places inclinées (épis)

Partie **Rangées**, « Inclinaison » : 90° (défaut), 75°, 60°, 45° ou 30° (paramètre moteur `slant`), pour les rangées intérieures et pour les places de bordure.

- **Place** : le rectangle largeur × longueur du réglage, pivoté de l'angle. Pas le long de l'allée `largeur / sin(angle)`, profondeur perpendiculaire `longueur × sin(angle) + largeur × cos(angle)` (4,67 m à 30°, 5,30 m à 45°, 5,58 m à 60°, 5,48 m à 75° pour 2,50 × 5,00). Neufert cote des profondeurs plus courtes à 45° et 60° (convention de débord sur bordure) : le moteur garde la géométrie du rectangle.
- **Voies** : largeur de voie de Neufert p. 272 selon l'angle et la largeur de place (interpolée entre 2,30 et 2,50 m) : 75° 5,00 m, 60° 4,00 m, 45° 3,00 m, 30° 3,00 m pour des places de 2,50 m. Le réglage « Largeur d'allée » ne vaut plus que pour l'anneau et le 90°. La voie sert alors de sens unique : les allées voisines sont parcourues en sens inverses, et chaque rangée double s'incline vers le sens de l'allée qu'elle borde (les sens sont imposés à l'analyse de circulation ; les repères du concepteur restent prioritaires). Une allée en impasse ne peut pas être à sens unique : elle est signalée.
- **Calcul** : chaque rangée double est étudiée dans un repère cisaillé où ses places redeviennent des rectangles ; les deux pentes alternent d'une rangée à l'autre. Les extrémités de rangée laissent des triangles, plantés.
- **Bordure** : chaque place est un parallélogramme dont le fond suit la limite (corde de `largeur / sin(angle)`) et dont l'avant est reculé de `profondeur × cotan(angle)` contre le sens de la limite. L'anneau devient une voie à sens unique de la largeur Neufert, parcourue dans le sens de la limite (les places restent à droite de la voie : anti-horaire sur le pourtour, horaire autour d'un bâtiment) ; ces sens sont imposés à l'analyse de circulation, sans repère visible. L'aire de manœuvre devant chaque place de bordure reste chaussée, et les rangées intérieures évitent les places de bordure et leur aire de manœuvre. En tête de colonne, contre une rangée voisine (angle où deux allées se rejoignent), le coin avant de la première place, en saillie vers l'arrière, ne vient pas au ras de l'angle de l'allée : une bordure droite d'au moins 0,75 m l'en sépare, que la rangée voisine soit posée avant ou après, l'angle de l'allée restant chaussée jusqu'à son coin (giration plus aisée, contour planté sans pointe). Une place inclinée dans l'autre sens n'a pas de coin en saillie et n'est pas concernée. Les contours plantés sont débarrassés des dents laissées par les opérations booléennes (pointe de moins de 30° dont un côté fait moins de 0,5 m). Les accès, les cheminements devant les portes et la bande de bordure prennent la profondeur inclinée.
- **Sens de circulation** : le sens des voies n'est connu qu'en fin de calcul, et l'analyse peut s'écarter des sens imposés (l'anneau converge souvent vers un accès qui sert de sortie). Les places qui déboucheraient à contresens de leur voie à sens unique (axe d'entrée, de l'ouverture vers le fond, contre la circulation lue à 1 m devant l'ouverture) sont reposées dans un second calcul, inclinées dans l'autre sens si celui-ci convient : place par place en bordure, partie de demi-rangée reposée à pente inverse dans les rangées (chevron avec la demi-rangée voisine). En bordure, l'inclinaison retenue vaut aussi pour le jeu laissé de part et d'autre des accès, et une place qui ne tient pas dans son inclinaison (tête de colonne contre un angle) prend l'autre quand elle donne dans le sens d'une voie à sens unique et que la colonne reprend plus loin dans cette autre inclinaison. Le second calcul garde le réseau et les sens du premier. Au droit d'un carrefour où le sens change, ni l'une ni l'autre inclinaison ne convient : la place reste telle quelle. Calcul environ deux fois plus long quand il y a des places à corriger ; quelques places perdues aux changements d'inclinaison (ruisseau sans servitude à 30° : 304 à 301).
- **Places au sortir d'un virage** : une place dont l'entrée revient sur l'approche (voir « Entrée depuis l'amont » au test des places) et que le test des places trouve impossible ou à plus de 3 reprises en arrivant de l'amont (même test que « Tester toutes les places » : Peugeot 3008, conducteur habile, voisines garées ; une place prise avec 3 reprises au plus reste, une place que la recherche ne conclut pas aussi) est retirée : son emplacement reste planté, ou la rangée de bordure voisine déborde sur lui au droit d'un angle saillant (une place de plus en bout de rangée) ; contrôle repris sur le plan obtenu tant qu'il retire des places (trois fois au plus), avertissement « N places retirées ». Une place dont l'entrée ne revient pas sur l'une des voies qui arrivent au carrefour n'est pas concernée. Valable à toute inclinaison. L'interface affiche d'abord le plan calculé sans ce contrôle (paramètre moteur `turns: false`), puis le remplace quand le contrôle, lancé dans un Web Worker, retire des places (en natif, 2 à 8 s sur les plans d'essai : une seconde environ par place qui demande des reprises) ; l'export DXF calcule le plan complet. Sur les 28 configurations d'essai, 2 places restent retirées (ruisseau à 60°, triangle à 45°) ; les autres places soupçonnées se prennent avec 2 reprises au plus, ou restent non conclues.
- **Effet sur le nombre de places** (scénario « rect », 302 places à 90°) : 295 à 75°, 276 à 60°, 248 à 45°, 184 à 30°. La bordure perd le plus (112 places à 90°, 107, 91, 72 puis 49) ; l'intérieur reste stable car l'anneau plus étroit libère de la profondeur.

## Giration

Menu **Giration** : épure tracée à la main, comme dans Covadis. « Tracer une trajectoire », puis toucher le plan : départ, points de passage ; le bouton Avant / Arrière pose un point de rebroussement (rond) et le tronçon suivant se fait en marche arrière (tirets). Terminer, Entrée ou double toucher lance la simulation ; Annuler retire le dernier point pendant le tracé.

Trait libre : dans le même mode, glisser dessine la trajectoire d'un trait (souris, doigt ou stylet) ; toucher pose toujours un point. Au lâcher, le moteur propose la trajectoire la plus proche du trait, comme un tracé routier : alignements droits et arcs de cercle tangents, une droite au départ et à l'arrivée (aussi courtes que dessinées, 0,5 m au moins), départ au début du trait. Les rayons ne descendent pas sous le rayon mini du point guidé (4,65 m en marche avant, 3,76 m en marche arrière) ; un trait tremblé ne crée pas de virage (un virage qui n'améliore pas l'ajustement de plus de 7 cm d'écart quadratique moyen est retiré) ; un demi-tour plus serré que deux rayons mini s'élargit en raquette (contre-virage, demi-tour, contre-virage). Le sens de marche est celui du bouton Avant / Arrière ; un trait remplace les points déjà posés. Si la trajectoire touche une bordure, un mur ou une limite, une recherche locale (Hooke et Jeeves, 400 simulations au plus, sommets voisins d'un contact écartés s'il le faut) déplace sommets et rayons : zéro contact d'abord, puis le moins d'alertes de marge, puis l'écart au trait le plus petit. Elle ne cherche pas un autre itinéraire ; s'il reste des contacts, le message les compte. Calcul sur un Web Worker, de quelques dixièmes de seconde à quelques secondes ; la trajectoire proposée est simulée, sélectionnée et modifiable comme les autres.

Édition de la trajectoire tracée, avec les gestes des limites de parcelle :
- toucher le trait sélectionne la trajectoire et le segment touché ; la croix ou Suppr efface la trajectoire (Annuler la rend) ;
- toucher un point le sélectionne : il se glisse, la croix le retire (deux points au moins) ; double toucher sur un point le retire, sur le trait ajoute un point ;
- au survol (ou après un toucher) d'un segment, trois boutons : ajouter un point au milieu, déplacer le segment, le courber ou le redresser ; un segment courbé prolonge sans cassure le segment précédent (arc tangent), sinon flèche de 15 % de la corde ; une poignée règle l'arc ;
- panneau du segment sélectionné : Droit | Courbe, rayon saisi (demi-cercle au plus), bouton Tangent qui recale l'arc sur le segment précédent (au rebroussement, sur le tracé repris en sens inverse) ; un rayon inférieur au rayon mini du point guidé est signalé en rouge : 4,65 m au milieu de l'essieu avant en marche avant, 3,76 m à l'essieu arrière en marche arrière (Peugeot 3008, conducteur courant ou habile) ;
- ajouter ou retirer un point ne change le sens de marche d'aucun autre segment ; les arcs sont discrétisés (un côté tous les 4° environ) pour le moteur et l'export DXF. La simulation est relancée à chaque modification.

- Véhicule de référence : Peugeot 3008 (3e génération, 2024), 4,54 × 1,90 m hors rétroviseurs, empattement 2,74 m, porte-à-faux 0,94 / 0,86 m, voie 1,63 m, garde au sol 0,198 m, pneus de 235 ; diamètre de braquage publié de 10,6 à 10,9 m selon la version, sans convention : 10,90 m lus entre trottoirs (11,95 m entre murs, calculé). Modèle bicyclette, épure de Jeantaud, volant à vitesse finie : roues tournées à 15°/s (habile), 10°/s (courant) ou 6°/s (prudent), échelle du CERTU reprise par Mensura, dans la limite de la direction (butée à butée en 4 s) ; braquage à l'arrêt aux seuls rebroussements, comme AutoTURN et Mensura, jamais pour le conducteur prudent.
- Le véhicule suit la trajectoire tracée (essieu avant en marche avant, essieu arrière en marche arrière) ; l'écart maximal et les tronçons non atteints sont signalés.
- Sorties : traces des huit flancs de pneus, enveloppe de carrosserie, marge de sécurité, véhicule à la position choisie (curseur, lecture), conflits typés : roue ou carrosserie contre bordure, mur (bâtiment) ou limite de parcelle ; la carrosserie ne heurte une bordure que si sa hauteur vue dépasse la garde au sol (0,198 m : une T2 de 0,16 m, trottoir compris, est survolée), et jamais celle d'un espace planté de 0,20 m au plus (Neufert p. 272, débord au-dessus d'un muret) : la caisse déborde au-dessus, sans alerte de marge, seuls les pneus butent. Une marge franchie est une alerte.
- Hypothèses (repliées sous le résultat) : conducteur Prudent, Courant ou Habile (par défaut), vitesse (5 km/h par défaut), marge (0,10 m), bordures T2 ou T3 et leur hauteur vue (0,16 m par défaut, Métropole Aix-Marseille-Provence).
- Bordures : contours de la surface roulable (chaussée, allées, accès, fonds de rangées, places) à l'intérieur de la parcelle, îlots des rangées compris. Bordure d'espace planté quand la pleine terre la longe (espaces plantés, îlots, noues, bassins, reculs, servitudes, comme dans le calcul des espaces verts) ; de trottoir le long d'un cheminement piéton ou d'un bâtiment. Les angles vifs des places inclinées, où la bordure ne mesure que quelques millimètres, suivent la même règle. Le plan affiché est contrôlé tel quel.
- **Test de toutes les places** (« Tester toutes les places ») : chaque place est jouée en entrée, en marche avant depuis la voie 10 m en amont, puis en sortie, en marche arrière vers l'allée, parking plein (toutes les places occupées, les deux voisines garées au pire, décalées de 0,10 m vers la place testée). La voiture garée est centrée sur l'axe de la place (du milieu du fond au milieu de l'ouverture, places en coin comprises), nez vers le fond : pare-chocs à 2 cm de la ligne quand le fond est une autre place (places jointes) ou un espace planté, à la marge plus 2 cm d'une bordure de trottoir, d'un mur ou d'une limite. La marge de sécurité ne vaut pas contre les voitures garées : places jointes, seul le contact compte. Manœuvre planifiée par A* hybride depuis la pose garée (le modèle bicyclette est réversible : une manœuvre parcourue à rebours en est une), dans l'espace position, cap et angle des roues : le volant tourne en roulant à la vitesse du profil, d'où des raccords en clothoïde et des traces de pneus continues ; braquage à l'arrêt aux seuls rebroussements. Recherche d'un seul tenant, puis avec une reprise au plus, puis sans limite : le moins de reprises possible.
- **Statuts** : une manœuvre est possible (trouvée sans contact), impossible (la voiture garée ne tient pas, ou le domaine de recherche a été exploré en entier sans solution : pas de 0,25 m, 5°, zone de 16 m) ou non conclue (budget de recherche épuisé, réglable). Un échec de recherche n'est jamais présenté comme une impossibilité.
- **Entrée depuis l'amont** : chaque entrée part de la voie, en amont, au premier point de la circulation situé à 10 m à vol d'oiseau de l'ouverture de la place (en remontant à travers virages et carrefours : après un virage, le départ est avant le virage), voiture alignée sur la voie dans le sens de la circulation, son centre à ce point ou jusqu'à 3 m plus en amont, jamais plus près. Faute de pouvoir partir de là, la place n'est pas accessible. Seule exception : une voie qui commence à l'accès depuis la rue, plus près, part de l'accès. Le plus souvent, la voiture suit la voie jusqu'au départ de la sortie parcourue à rebours, sans braquage à l'arrêt à la jonction ; sinon (virage, carrefour), l'entrée est cherchée depuis l'amont. Arriver en marche avant puis reculer avant d'entrer compte deux reprises. Les pneus ne passent jamais une bordure : ils restent sur la chaussée et les places, jamais sur la pleine terre. À défaut d'entrée, la place est rouge ou grise, motif « entrée impossible en arrivant de l'amont » ou « entrée depuis l'amont non conclue ». Budget de la recherche sans limite de reprises : 150 000 états.
- **Verdicts** : vert, d'un seul tenant ; bleu, avec reprises (3 au plus) ; orange, sous condition (marge entamée ou plus de 3 reprises) ; rouge, impossible ; gris, non conclu. À l'écran, vertes et bleues partagent la pastille verte. Repères doublés d'une forme : rond, triangle, carré, anneau. Marge minimale mesurée (distance de la caisse aux obstacles). Calcul réparti sur plusieurs Web Workers (un par cœur disponible, quatre au plus), par lots ; toucher une place montre sa manœuvre, ou la moins mauvaise si aucune n'est possible. Un plan modifié efface les verdicts.
- **Collisions continues** : entre deux poses, la caisse balaye au plus l'enveloppe convexe de ses deux empreintes agrandie de la flèche de l'arc décrit par son coin le plus éloigné du centre de rotation ; ce contrôle exact par excès remplace l'échantillonnage (épure et test des places). La marge, simple alerte, reste contrôlée aux échantillons. Les pneus, seuls arrêtés par une bordure d'espace planté, sont contrôlés à l'angle réel des roues, élargis de 1 cm pour couvrir leurs traces entre deux poses.
- Calques `Trajectoire et roues`, `Carrosserie`, `Marge de sécurité`, `Conflits`, `Verdicts des places` ; après le test, les places vertes (avec ou sans reprises) n'ont qu'une pastille verte, les orange et les rouges montrent en plus la caisse balayée et les traces des pneus de leur entrée (calques `Carrosserie` et `Trajectoire et roues`), ou la caisse garée si elle ne tient pas ; export DXF sur `GIR_TRAJECTOIRE`, `GIR_ROUES`, `GIR_CARROSSERIE`, `GIR_MARGE`, `GIR_VEHICULE` (gabarit tous les 2 m), `GIR_CONFLITS`.

## Export tableur (XLS)

Menu **Exporter**, bouton « Télécharger le tableur XLS » : classeur XML Spreadsheet 2003 (`.xls`, lu par Excel, LibreOffice et Numbers, sans bibliothèque). Feuille **Synthèse** : projet (dates de création et de dernière modification, conservées dans le navigateur avec le projet), emplacement (commune, références cadastrales, latitude et longitude WGS84 du centre de la parcelle), places (total, standard, PMR, IRVE, bordure et cœur, conformités, parts), arbres, surfaces et ratios (enrobé, espaces verts, m² par place, places par hectare), hypothèses de calcul et estimation financière (tranche, ratios, totaux mini, maxi et central, avec ou sans études et MOE). Feuille **Barème** : le barème en vigueur et la tranche appliquée.

## Export DXF

Bouton **Exporter** : fichier DXF AutoCAD 2010 (texte UTF-8), unités en mètres, au choix en **RGF93 / Lambert-93** (EPSG:2154) ou en **RGF93 / CC** de la zone du site (EPSG:3942 à 3950, CC44 à Nice).

- Chaîne de coordonnées : repère local → Web Mercator → RGF93 géographique → conique conforme de Lambert sur l'ellipsoïde GRS80. Projections vérifiées contre PROJ à moins d'un millimètre ; sommets cadastraux restitués au centimètre.
- Un calque AutoCAD par calque de l'application ; les calques masqués sont exportés éteints. Le cadastre est limité à l'emprise.
- Entités : `LWPOLYLINE` (contours), `HATCH` (trames : espaces verts, bâti, servitudes, places PMR), `TEXT` (numéros de parcelle, sections, communes, cartouche), `INSERT` du bloc de marquage `SIG_FLECHE` et des blocs d'habillage : `VEH_CITADINE`, `VEH_COMPACTE`, `VEH_BERLINE`, `VEH_BREAK`, `VEH_SUV`, `VEH_UTILITAIRE`, `ARB_FEUILLU`, `ARB_PIN`, `ARB_OLIVIER`, `ARB_PALMIER`, `ARB_CONIFERE`. Les blocs sont dessinés en vraie grandeur (véhicules) ou au rayon unitaire (arbres, insérés à l'échelle du houppier), sur le calque 0 en couleur DUBLOC ; leur orientation tient compte de la convergence des méridiens.

| Couche | Calques AutoCAD |
|---|---|
| Projet | `PRJ_PARCELLE`, `PRJ_RECUL`, `PRJ_VOIRIE`, `PRJ_SIGNALISATION`, `PRJ_RAMPES`, `PRJ_GIRATIONS`, `PRJ_NOYAUX`, `PRJ_PLACES`, `PRJ_PLACES_PMR`, `PRJ_PLACES_IRVE`, `PRJ_PLACES_IRVE_EQ`, `PRJ_VOIRIE_BAS`, `PRJ_PLACES_BAS`, `PRJ_PLACES_IRVE_BAS`, `PRJ_PLACES_IRVE_EQ_BAS`, `PRJ_ILOTS`, `PRJ_NOUES`, `PRJ_BATIMENTS`, `PRJ_ESPACES_VERTS`, `PRJ_BASSIN_TALUS_HAUT`, `PRJ_BASSIN_TALUS_BAS`, `PRJ_SERVITUDES` |
| Structure | `STR_DALLE`, `STR_DALLE_BAS`, `STR_MUR`, `STR_FACADES`, `STR_POUTRES`, `STR_POTEAUX`, `STR_AXES`, `STR_REPERES` |
| Coupes | `COU_TERRAIN`, `COU_NATUREL`, `COU_OUVRAGE`, `COU_COTES` |
| Habillage | `HAB_VEHICULES`, `HAB_ARBRES` |
| Relief | `TER_COURBES`, `TER_COURBES_MAITRESSES`, `TER_ALTITUDES` |
| Occupation du sol | `OCC_VOIRIE`, `OCC_BATI` |
| Cadastre | `CAD_PARCELLES`, `CAD_NUMEROS`, `CAD_FEUILLES`, `CAD_COMMUNES` |
| Giration | `GIR_TRAJECTOIRE`, `GIR_ROUES`, `GIR_CARROSSERIE`, `GIR_MARGE`, `GIR_VEHICULE`, `GIR_CONFLITS` |
| Repères | `EMPRISE`, `INFO` (système de coordonnées, sources, bilan) |

Le squelette du fichier (en-tête, tables, calques, types de ligne, blocs) est produit par ezdxf (`tools/dxf_template.py`) ; chaque export est relu par ezdxf dans les tests, sans erreur d'audit.

## Parking en ouvrage (Silo, lot 1)

Type d'étude **Structure**. Le lot 1 dessine le plateau dans la zone constructible ; le lot 2 ajoute les niveaux, les rampes, les escaliers et l'ascenseur ; la maquette IFC à plusieurs niveaux suit.

- **Module** : place + allée + place (2 × 5,00 + 6,00 = 16,00 m avec les réglages par défaut), places à 90° seulement, 3 places au plus entre poteaux (réglable) : les travées d'une rangée sont réparties également, elles diffèrent d'une place au plus et chaque file tombe sur une séparation de places (16 places : 3, 2, 3, 3, 2, 3 au lieu de 3, 3, 3, 3, 4). Rangées de pignon et allées transversales si la dalle le permet (Places, « Le long des pignons ») : les places de pignon se calent contre les files intérieures, le reste part contre les façades, et une file de poteaux en tête de ces places coupe la portée entre la façade et le début des rangées.
- **Niveaux et rampes** (parties Niveaux et Rampes : nombre, hauteur d'étage, disposition, pente, largeur) : au-delà d'un niveau, deux rampes droites à sens unique, montée depuis un bout, descente depuis l'autre, superposées d'un niveau à l'autre. Implantation **en rangée** (le long des allées, au début d'une rangée de façade, voie contre l'allée ; deux modules au moins), **en pignon** (en travers des allées, dans la bande de pignon contre l'allée transversale ; trois modules au moins), en **hélice** (deux tours hélicoïdales à sens unique, montée à un bout, descente à l'autre, un tour par niveau ; gabarit Neufert de la rampe courbe à une voie : mur intérieur R 4,00, voie de 4,00 m entre R 5,00 et R 9,00, bordure R 9,50 ; porte de chaque niveau tangente à la voie ouest de l'allée transversale ; quarts de tour des allées jusqu'à la porte, 2 × 6,50 = 13,00 m d'une allée à l'autre : deux modules au moins ; bande d'extrémité de 21,80 m, places de pignon contre l'allée transversale ; pente dans l'axe de la voie, 6,6 % pour 2,90 m d'étage) en **plateaux inclinés** (même plan que les demi-niveaux, mais les deux modules eux-mêmes en pente de sens opposés, un demi-étage chacun sur la longueur des rangées, reliés par des demi-tours horizontaux à double sens ; pente des places de 7,5 % au plus, NF P 91-100 § 3.4, refusée au-delà ; alerte au-delà des 6 % conseillés par Neufert ; places PMR sur une partie horizontale) ou en **demi-niveaux** (deux demi-plateaux d'un module décalés d'un demi-étage, joint de 0,50 m, reliés à chaque bout par une demi-rampe en U à double sens : voie intérieure de 3,50 m au rayon extérieur 8,50 m pour monter, voie extérieure de 3,00 m pour descendre, NF P 91-100 § 3.3 ; allées à double sens, circulation à droite ; pente dans l'axe de la voie intérieure, 6,8 % pour 2,90 m d'étage ; zone d'extrémité de 11,80 m sans places de pignon ; chaque niveau compte deux demi-plateaux, leur cote est écrite sur le plan ; au rez, celui par lequel on entre est au niveau de la voie, l'autre un demi-étage au-dessus ou au-dessous, « Échanger les bouts » les échange), en rampe **latérale** (un seul module et, le long de sa façade haute, hors des rangées, une rampe droite à double sens ; le plus étroit des parcs à rampe, 25,50 m avec les réglages par défaut ; à chaque bout, l'allée transversale sert de demi-tour entre l'allée et la rampe, et les deux sens s'y croisent ; la rangée basse se prolonge devant ces allées ; même nombre de places à tous les niveaux ; sur un versant, la rampe est du côté de l'amont, « Échanger les bouts » l'envoie à l'aval), en **hélice à double sens** (une seule tour au premier bout, Neufert rampe courbe à deux voies : voie intérieure qui monte, extérieure qui descend, R 13,10 hors tout ; un tour par niveau ; allée transversale du premier bout élargie à 8,10 m, ses deux voies dans le prolongement des deux voies de la tour ; les deux sens se croisent aux carrefours avec les allées ; bande de 26,475 m au premier bout, ordinaire au second ; deux modules au moins), en **hélices hors dalle** (les mêmes tours, à la même place, mais la dalle s'arrête à la file derrière l'allée transversale, 15,50 m de retrait à chaque bout pour des allées de 6,00 m ; la tour n'entre dans la dalle que par sa porte ; plateaux rectangulaires sans places de pignon ; l'emprise comprend les tours, la dalle non ; choix de fonctionnement que le mode Auto ne retient pas), ou en **double sens au centre** (tour au milieu des rangées, entre deux allées qui passent de part et d'autre ; portes à l'ouest sur une allée de 8,10 m, allée transversale à l'est ; trois modules), **en anneau** (tour contre l'allée transversale du premier bout élargie à 8,10 m ; sur un plan carré, le parking entoure la tour) ou **en façade** (tour au milieu d'une façade longue, en grande partie hors de la dalle ; allée de rive élargie à 8,10 m devant elle, entrée et sortie dans le sens de l'allée ; deux modules ; choix de fonctionnement que le mode Auto ne retient pas) ; **Auto** construit les huit et garde celle qui laisse le plus de places par niveau courant ; une place dont l'avant donne sur une rampe est retirée ; la recherche de dalle fait passer les emprises où les rampes tiennent avant les autres. Voie de 3,25 m par défaut pour les rampes droites (2,75 + 2 × 0,25, Neufert p. 274-276), réglable de 3,00 m (NF P 91-100, § 3.3) à 5,00 m. Voie des tours hélicoïdales de 4,00 m par défaut, réglable jusqu'à 6,00 m : la tour, sa bande et l'allée qui la dessert s'agrandissent d'autant. La pente ne se règle que pour les rampes droites ; ailleurs elle découle du tracé et le résumé la donne. « Échanger les bouts » fait faire un demi-tour au plateau : la montée passe à l'autre bout, on roule toujours à droite, et les files se numérotent depuis la montée. Longueur horizontale L = h / p + (10 + 15) × p / 2 (pente ≤ 18 %, raccords R 10 en sommet et R 15 en pied, NF P 91-100 § 3.4) : 18,36 m pour 2,90 m d'étage à 18 %.
- **Girations** (Rampes, « Épures de giration ») : épure de chaque entrée et sortie de rampe au gabarit de la NF P 91-100 § 3.3 (voie de 4,00 m en courbe, rayon extérieur 8,50 m ; 3,00 m en ligne droite ; trajectoire au milieu de la voie, rayon 6,50 m). Entrée en rangée : depuis une autre allée, deux quarts de tour par l'allée transversale ; sortie en S dans l'allée voisine. En pignon : un quart de tour depuis l'allée la plus éloignée, un autre vers l'allée opposée. Une épure qui touche un poteau, l'autre rampe ou une façade est dessinée en rouge et signalée. Places et poteaux retirés dans l'emprise des rampes (poutres aussi) ; poteaux retirés aussi aux abords de la voie ; places des épures retirées seulement aux niveaux où l'épure sert (extrémité basse : tous sauf le dernier ; haute : tous sauf le rez). Au dernier niveau, la montée qui arrive laisse une trémie. Le plan montre un niveau courant ; le bilan donne les places au rez, par niveau courant, au dernier et au total. Autres contrôles : hauteur libre perpendiculaire à la rampe (2,00 m plus la flèche du raccord de sommet, sous le plancher du dessus). Calques DXF `PRJ_RAMPES` (voie, axe fléché, « Montée 18 % ») et `PRJ_GIRATIONS` (contour et trajectoire). Corpus des types de rampes, exemples et conditions : `docs/corpus-rampes.md`. La maquette IFC reste à un niveau (niveau courant) pour l'instant.
- **Niveaux** (pile de niveaux à droite du plan, dès deux niveaux) : le plan montre le rez, l'étage courant ou le dernier niveau, avec leur nombre de places. Les étages intermédiaires sont identiques et forment une seule entrée. Le rez et le dernier niveau gagnent les places que l'épure de giration d'un bout de rampe n'occupe pas à ce niveau.
- **Rez payant** (partie Contrôle d'accès) : contrôle d'accès dans la rangée de façade la plus proche de l'accès du site. Voies de 2,50 m séparées par des îlots (Neufert p. 274-276), entrée, sortie et voies réversibles, barrières et bornes ; local d'accueil de deux places, murs de 0,20 m, la place accolée au mur passant à 2,60 m. Les places ne sont prises qu'au rez : le dispositif se voit au niveau RDC.
- **Rampes à la main** (rampes le long des allées) : glisser une rampe sur le plan la déplace le long de sa rangée ou vers une autre ; le moteur la recale au plus près, l'aborde en S depuis l'allée voisine et réorganise places, poteaux, escaliers et épures. Double appui sur la rampe : retour au placement d'office.
- **Places adaptées et recharge** (`src/ouvrage/adaptees.rs`) : les mêmes à chaque niveau, au plus près des ascenseurs, à défaut des escaliers ou de l'accès. Les poteaux tiennent la trame : deux places de 3,30 m et leur passage commun prennent trois places courantes entre deux files, sans poteau dedans ; seule, une place adaptée en prend deux. Le nombre exigé, compté sur tout le parc, est réparti entre les niveaux et arrondi au-dessus. Puis les places de recharge les plus proches, dont une adaptée, et leurs bornes. Sur des plateaux inclinés, aucune place adaptée n'est posée (pente de plus de 2 %) et l'écart est signalé. La maquette IFC leur donne leur propre type et `HandicapAccessible`.
- **Escaliers et ascenseur** (partie Escaliers ; « Largement ventilées » dans Façades) : au-delà d'un niveau, cages placées dans l'emprise de places présentes à tous les niveaux, au même endroit d'un niveau à l'autre, porte sur l'allée ; un ascenseur contre le premier escalier, un second sur demande contre le premier ou, faute de place, contre un autre escalier. En demi-niveaux, les deux demi-plateaux d'un niveau sont décalés d'une demi-hauteur : au choix (« Ascenseurs »), un second ascenseur sur l'autre demi-plateau, chacun desservant un demi-niveau sur deux (par défaut), ou un seul ascenseur et un escalier de liaison (`NY/L1`) qui prend deux places dos à dos et le joint entre elles, places PMR alors du côté de l'ascenseur. Règle de l'arrêté du 9 mai 2006 (ERP type PS), article PS 13 § 1 : toute place à 40 m au plus d'un escalier quand elle se trouve entre deux escaliers opposés, 25 m sinon ; 50 et 30 m dans un parc largement ventilé (PS 3 : deux façades opposées ouvertes à 50 % au moins, à moins de 75 m l'une de l'autre ; le bilan signale une dalle dont toutes les façades opposées sont à 75 m ou plus). Distances dans l'axe des circulations depuis l'axe de la place : allées, allées transversales, demi-rampes ou demi-tours en bout de plateau. « Entre deux escaliers opposés » : un escalier dans chaque sens de départ, deux escaliers différents, chacun à 40 m au plus ; une place de rive d'angle, en cul-de-sac, relève des 25 m. Choix : ajout un à un de l'escalier qui laisse le moins de places hors de portée, puis retrait des escaliers inutiles, remplacement de deux escaliers par un seul quand c'est possible, et déplacement en façade et au plus près des places. Le bilan donne le nombre d'escaliers et la plus grande distance ; la largeur des volées se règle (0,90 m au moins, PS 13 § 3 ; 1,40 m pour deux unités de passage) : quand deux volées et leurs voiles de 0,20 m dépassent la largeur d'une place, la cage prend la place voisine, et l'écart est signalé si aucune n'est libre ; le désenfumage et l'accès des secours sont à vérifier. À la main : une cage se glisse d'une place à une autre (elle se soulève, la place visée s'ouvre, elle s'y cale à la dépose) ; « Ajouter » propose escalier, ascenseur et, en demi-niveaux, escalier de liaison ; la croix retire la cage sélectionnée ; « Placement automatique » revient au choix du moteur. Les positions sont des points du site, recalés sur la place la plus proche présente à tous les niveaux ; elles suivent la dalle déplacée ou tournée, et le bilan PS 13 est refait à chaque fois (une porte dans l'épure d'une rampe est signalée). Calque DXF `PRJ_NOYAUX` (cage, volées et marches, croix de l'ascenseur, repères E1, A1, L1).
- **Bande piétonne** (Voies, `src/ouvrage/pietons.rs`) : de 0,80 à 1,60 m, prise dans chaque allée au ras des places, sans perdre de place. Elle va du côté des portes d'escalier, à défaut côté façade ; des passages rayés d'équerre relient les allées par la transversale des ascenseurs ou des escaliers et mènent aux portes d'en face, avec le moins de traversées possible. Le réseau est d'un seul tenant, sauf en demi-niveaux et plateaux inclinés, où chaque demi-plateau a le sien. La conformité vérifie qu'il reste 5,00 m d'allée (NF P 91-100, tab. 2). À la porte d'une tour hélicoïdale, un passage rayé remplace la bande. Les bandes croisent les épures de giration aux bouts des allées. Calque DXF `PRJ_PIETONS`.
- **Plate-forme** (Surface et Structure ; partie du même nom, ou toucher le sol autour du parc ; `src/plateforme.rs`) : le sol nivelé du projet, sur toute la parcelle. Sa cote pilote la 3D, les volumes et l'altitude de la maquette IFC ; elle s'inscrit sur le plan et dans le DXF (calque `PRJ_PLATEFORME`).
  - **Calage** : *Équilibré*, altitude moyenne du terrain, autant de déblai que de remblai ; *Entrée*, altitude de la voie devant la première entrée (médiane entre 1 et 4 m hors de la parcelle) ; *Imposé*, la cote saisie. La cote vaut au repère dessiné sur le plan, au milieu de la parcelle pour un parc de surface. Sans relief, seule la cote saisie compte.
  - **Niveaux** (Surface) : un, deux ou trois, reliés par des rampes. Sur un versant, plusieurs niveaux abaissent les murs en limite et réduisent la terre à déplacer, contre des places. Voir « Surface en niveaux ».
  - **Pente** (Surface) : de 0 à 10 % ; vide, celle du terrain, 2 % au plus pour que les places adaptées soient admises partout. Elle descend avec le terrain, dans sa direction, le long des rangées ou en travers. Sous un ouvrage, la plate-forme est horizontale.
  - **Bilan** : déblai et remblai en place, sans foisonnement ni la fouille d'un parc enterré ; terre à retenir en limite de parcelle, au plus haut, comme si aucun talus ne l'adoucissait.
  - **Voie à l'entrée** : l'écart d'altitude avec la plate-forme. Au-delà de ce que l'accès rattrape avant la dalle ou les premières places (5 % sur 4 m puis 18 %, NF P 91-100 § 3.4), une rampe d'accès le reprend en Surface (voir « Rampe d'accès ») ; ailleurs, il est à justifier.
- **Arrivée par un étage** (Niveaux, « Entrée par » ; `src/ouvrage/arrivee.rs`) : sur un versant, quand la voie est trop haute pour rejoindre le rez, une passerelle la relie au niveau qui lui fait face. **Auto** ne s'en sert que dans ce cas ; on peut aussi choisir le niveau, ou garder le rez. En rampes automatiques, les demi-niveaux et la rampe latérale se comparent aux autres une fois posés sur la pente : places, terre, mur, vide et hauteur, et non les seules places d'un plateau.
  - **Passerelle** : 5,50 m entre garde-corps (deux voies, NF P 91-100 § 3.3), 5 % au plus pour servir aussi aux personnes en fauteuil, rayon de 8,50 m si elle tourne. Elle entre au bout d'une allée ou à travers une rangée ; les places du passage manquent à ce niveau seulement.
  - **Sol** : la parcelle n'est pas nivelée. Le terrain est creusé sous la dalle en amont, avec un mur au nu des façades ; en aval, les poteaux descendent jusqu'au sol naturel. Le bilan donne la terre à creuser, la terre retenue et le vide sous le rez.
  - **Implantation** : celle qui vaut le plus, une place comptant pour 300 m³ de terre ; s'en déduisent la terre, les murs, le vide porté, la passerelle et la hauteur, deux fois pour ce qui dépasse de la voie. Ces poids classent des positions entre elles, ce ne sont pas des coûts. Même calage que la plate-forme : *Entrée* met l'étage au niveau de la voie, *Imposé* fixe le rez.
  - **Entrée** : si aucune passerelle ne passe par l'entrée posée, le moteur la fait glisser le long de la voie, suivie sur le relief : sol presque plat de 1 à 4 m au-delà de la limite, sans marche.
  - **Contrôles** : pente de la passerelle ; façades fermées par la terre au rez (PS 3) ; mur et vide à justifier. En demi-niveaux, la cote donnée est celle du demi-plateau bas ; le haut, un demi-étage au-dessus, est tourné vers l'amont, sauf si l'on inverse le sens. Le contrôle d'accès n'est pas proposé, il se place au rez.
- **Parc enterré** (Niveaux, « Position » ; `src/ouvrage/enterre.rs`) : un à quatre niveaux sous une dalle plantée au niveau du sol, sans étage au-dessus. Les niveaux se comptent depuis le sol, R-1 en haut ; la surface se montre aussi, en plan et en 3D. Demi-niveaux, plateaux inclinés, tours hors de la dalle et rez payant n'y sont pas proposés.
  - **Rampe d'accès** (Rampes, « Accès ») : **dehors**, droite, à double sens, de 6,50 m entre murs (Neufert ; 5,50 m au moins, NF P 91-100 § 3.3), du nu de la paroi jusqu'à un palier de 4,00 m avant la voirie (NF P 91-100 § 3.4) ; elle prend une suite de places à R-1. **Dans le parc**, les deux rampes entre niveaux montent jusqu'au sol, à l'aplomb les unes des autres. **Auto** la met dehors pour un seul niveau, si le terrain la reçoit et si elle rejoint l'entrée sans virage serré ; sinon dans le parc. Longueur : même formule que les autres rampes, terre comprise ; 23,21 m à 15 % pour 3,20 m, plus le palier.
  - **Voie de surface** : de la tête de rampe à l'entrée du terrain, au rayon extérieur de 8,50 m (NF P 91-100 § 3.3), hors des bâtiments, espaces verts, bassins, trémies et cages. Un virage plus serré ou une rampe isolée est signalé. Aucune cage ni gaine sous le demi-tour devant une rampe.
  - **Escaliers** : 40 et 25 m (PS 13), une place pour la cage et la place voisine pour le sas (9,66 m², 3 m² exigés) ; l'ascenseur contre un sas.
  - **Recoupements** (PS 12) : un compartiment jusqu'à 3 600 m², sinon 3 000 m² chacun, 6 000 m² avec des sprinkleurs. Murs de 0,20 m sur une file, en travers des allées ou entre deux rangées dos à dos, portes dans les allées.
  - **Désenfumage** (PS 18) : extraction de 900 m³/h par véhicule, 600 avec des sprinkleurs, amenée d'air de 75 %. Par compartiment, deux gaines aux deux bouts, un conduit par niveau, air à 8 m/s (hypothèse), et à R-1 un local de deux places contre chaque gaine (hypothèse).
  - **Sprinkleurs** (PS 29) : au choix jusqu'à deux niveaux, d'office au-delà. **Tenue au feu** (PS 6) : 2 h, 1 h 30 avec des sprinkleurs ; la réduction à 1 h jusqu'à deux niveaux n'est pas appliquée.
  - **Paroi et couverture** : paroi de 0,60 m par défaut, porteuse, sans poteau contre elle ; couverture épaissie comme la racine de sa charge, 10 kN/m² de toiture plantée au lieu de 3,5 (Neufert), et 20 kN/m³ de terre au-delà de 0,30 m. Hypothèses d'esquisse : l'étude de sol, la nappe, le calcul de structure et l'étude de désenfumage restent à faire.
  - Calques DXF `PRJ_SURFACE` (voie, rampe d'accès), `PRJ_VENTILATION` (gaines et locaux) ; paroi et recoupements dans `STR_MUR`. La maquette IFC décrit R-1, à sa profondeur, avec sa paroi, ouverte devant la rampe d'accès, et ses recoupements.
- **Portée** (densité de la trame en travers des allées, partie Poteaux et poutres) :
  - **Longue** : poteaux en façade et en dos à dos, dans le premier 1,10 m du fond de place (NF P 91-100, fig. 2 : largeur au droit de l'obstacle ≥ 2,00 m) ; portée d'un module (15,70 à 16,00 m).
  - **Moyenne** : poteaux en tête des deux rangées de chaque dos à dos (11,65 / 8,10 / 11,65 m pour deux modules).
  - **Courte** : poteaux en tête de chaque rangée, de part et d'autre de chaque allée (8,10 m au plus) ; plancher-dalle envisageable.

  En tête de place, le nu du poteau est à « Retrait en tête » du bord de l'allée : 0,65 m par défaut, minimum sans surlargeur (NF P 91-100, tab. 3), et le poteau reste entier dans les 1,25 m côté allée pour garder libre la zone des portières (Neufert p. 274). Le bilan signale un retrait plus faible ou un poteau qui sort de cette bande, et affiche la portée en travers. Plateau de 32,40 × 60 m : 84 places en portée longue, 82 en moyenne et en courte (une place de pignon de moins par façade).
- **Sens des poutres** : en travers des allées ou le long, là où le plancher a des poutres (préfabriqué, béton coulé en portée moyenne). L'autre sens échange la portée de la poutre et celle de la dalle, et le plancher se redimensionne. Les solives d'un plancher mixte restent en travers.
- **Voiles** (`src/ouvrage/enveloppe.rs`) : 0,20 m d'épaisseur dans la rive, sans prendre de place, en pignon, le long des allées ou sur les quatre façades. Une travée par façade, deux au-delà de 40 m (5,00 m contre un poteau quand la travée dépasse 8,00 m), loin des entrées, des tours et des cages. Position d'esquisse : le contreventement reste à calculer.
- **Façades** (partie Façades) : ouverte (garde-corps plein de 1,00 m), ventelles, ou maçonnerie percée de baies, avec leur part de vide (70 % au plus). Au rez, elles s'interrompent au bout de l'allée la plus proche de chaque entrée, ou devant le contrôle d'accès. Pour un parc dit largement ventilé, la conformité mesure les ouvertures (PS 3) : deux façades opposées à moins de 75 m, ouvertes à 50 % de leur hauteur libre voiles déduits, et 5 % au moins de la surface du niveau.
- **Emprise** : recherche du plus grand plateau rectangulaire inscrit (trame 0,50 m, orientations des limites et tous les 3°) qui maximise le nombre de places. Un angle imposé dans Voies est respecté.
- **Édition de la dalle** : toucher la dalle la sélectionne. Glisser à l'intérieur la déplace ; la pastille ronde la fait tourner (aimantée au degré et aux directions des limites) ; les barrettes au milieu des côtés l'étirent, côté opposé fixe, par modules entiers en travers et par places entières en long. « Tourner les allées » garde l'emprise et passe les allées à 90° ; « Emprise automatique » revient à la recherche. Une dalle dessinée peut sortir des reculs : le bilan le signale.
- **Système constructif** (partie Poteaux et poutres) : il fixe le plancher, ses produits et sa retombée (`src/ouvrage/systemes.rs`, chaque valeur avec sa source). Choisir un système applique ses valeurs par défaut (poteau, largeur de place).

  | Système | Longue | Moyenne | Courte |
  |---|---|---|---|
  | Béton coulé en place | dalle post-contrainte allégée 40 cm, sans retombée (silo République, Reims) | poutres BA en travers h = L/15 et dalle pleine e = L/30 (BAEL 91) | plancher-dalle, 22 à 35 cm pour 8 à 12 m (interpolé) |
  | Préfabriqué béton | dalles alvéolées 1,20 m + compression 5 cm sur poutres précontraintes à retombée ≤ 15 cm : plus petite dalle NERVA (Rector) dont la portée courante (portée maximale / 1,4, rapport des FDES) couvre la portée ; places de 2,40 m (2 dalles) | idem | idem |
  | Mixte acier-béton | dalle mixte 14 cm sur bac collaborant, solives sur les files de poteaux : IPE 400 à 2,50 m, IPE 550 à 5,00 m (ArcelorMittal, Car parks in steel ; AFGC 2017) ; 2 places au plus entre poteaux par défaut ; poteaux HEA 180 (parking CHL, Luxembourg) | non prévu | non prévu |

  Hauteur d'étage minimale : 2,20 m sous plafond et 2,00 m sous poutre (NF P 91-100, § 3.2), plus l'épaisseur et la retombée du plancher ; le bilan l'affiche et signale une hauteur d'étage plus faible. Avertissements : travée qui n'est pas un multiple de 1,20 m en préfabriqué (dalles à démoduler), portée hors gamme ou au-delà de la portée courante, acier-béton hors portée longue ou à plus de 4 places entre poteaux. Les portées sont des entraxes de files (valeur sûre).

  **Poutres et solives**, de poteau à poteau : en travers des allées sur chaque file transversale (béton coulé en portée moyenne, section 0,4 h × h ; acier-béton, solives IPE), ou le long des allées sur chaque file longitudinale (préfabriqué, poutres en T renversé 110 × 45 cm, retombée 15 cm, 10 m au plus). Dessinées en tirets dans le calque Structure (elles sont sous la dalle), calque DXF `STR_POUTRES`, `IfcBeam` dans la maquette (`JOIST` pour les solives), de la hauteur de la retombée sous la toiture, types nommés par profil (`PKM_Poutre_BA_32x78`, `PKM_Poutre_PP_T_110x45`, `PKM_Solive_IPE550`). Avertissements : solives à plus de 5,00 m (hors guide), bac à étayer au-delà de 5,00 m aux extrémités, poutres précontraintes au-delà de 10 m.
- **Trame** : axes repérés 1, 2, 3… et A, B, C… ; dalle, poutres, poteaux et axes forment le calque « Structure ». Hauteur d'étage, plancher, sections de poteaux et rive de façade sont des hypothèses d'esquisse à confirmer par le bureau d'études et le fabricant.
- **Normes** (`src/ouvrage/normes.rs`) : valeurs NF P 91-100, Neufert, PS (arrêté du 25 juin 1980), accessibilité, chacune avec sa source ; longueurs de rampe et flèches de raccordement calculées.
- **DXF** : calques `STR_DALLE`, `STR_MUR` (voiles), `STR_FACADES`, `STR_POUTRES`, `STR_POTEAUX`, `STR_AXES`, `STR_REPERES`.
- **Maquette IFC** (menu Exporter, « Télécharger la maquette IFC ») : IFC4 (ISO 16739-1:2018), écrite par le moteur Rust. Structure spatiale Projet / Site / Bâtiment / Niveau ; `IfcSlab` (dalle et toiture), `IfcColumn`, `IfcBeam`, `IfcWall` (voiles, murs de façade), `IfcCurtainWall` (ventelles), `IfcSpace` PARKING pour chaque place et chaque allée (`Pset_SpaceParking`), `IfcGrid` de la trame ; types partagés nommés par produit (`PKM_Plancher_DAP_NSC27+5`, `PKM_Poteau_Acier_17x18`, `PKM_Poteau_BA_30x60`…) et propriétés `PKM_Stationnement`. Identifiants stables d'un export à l'autre (dérivés du repère de chaque élément). Géoréférencement `IfcMapConversion` en Lambert-93 ou CC quand le site est sur fond de carte. Contrôle : `python3 tools/check_ifc.py fichier.ifc` (ifcopenshell, règles EXPRESS). Import Revit non encore vérifié.

## Parc en pente

Type d'étude **Pente** (ou `?type=pente`) : un parc en plateaux au bord d'une route, sur un versant. Il lui faut le fond de carte IGN : relief, et tronçons de route et bâtiments de la BD TOPO.

Le calcul part de la coupe. Une file de places est posée contre la route, élargie à la largeur demandée ; les plateaux, les poteaux, la rampe, le mur et la terre en découlent. Quatre partis sont étudiés côte à côte :

| Parti | Plateau haut | Plateau bas |
|---|---|---|
| Deux plateaux | rangée, voie, rangée | rangée, voie, rangée |
| Balcon et terrasse | une rangée prise depuis la route | rangée, voie, rangée |
| Balcon et file | une rangée prise depuis la route | rangée, voie |
| Un plateau | rangée, voie, rangée | |

- **Position** : la file glisse le long de la route et tourne de 15° au plus. Chaque position est jugée sur la terre, le mur, les poteaux, la longueur et la pente de la rampe, la route à élargir, la hauteur. Avec un nombre de places demandé, la file la plus courte qui le tient ; sinon la plus longue, tant qu'une place de plus ne coûte pas trop. Le parti conseillé est celui qui passe avec le moins de plancher, ou celui qui a le plus de places.
- **Position à la main** : la façade sur la route est un trait rouge à deux poignées. Tirer un bout l'allonge, le raccourcit ou le tourne, l'autre reste ; glisser le trait ou l'entrée déplace le tout. Le moteur pose le parc au plus près, contre la route, à un nombre entier de portiques, rampe comprise et sans déborder ; il garde le parti choisi. En 3D, le geste se fait à l'altitude du plateau haut et le terrain se recoupe quand le doigt s'arrête. « Placement automatique » revient au choix du moteur (`site.file`, `src/pente/recherche.rs`).
- **Plateau haut** : de plain-pied avec la route, ramenée à une droite ; sa pente reste sous 2 % en tout sens pour les places adaptées, qui y sont toutes. Devant une route plus raide il s'en écarte : au-delà de 0,30 m, les rangées prises depuis la route sont écartées. La recharge y est placée d'abord, à l'air libre.
- **Rampe** (NF P 91-100, § 3.3 et 3.4) : double sens, au bout du parc, virage de 8,50 m de rayon, 5 % sur 4 m au débouché, 18 % au plus ou la pente maximale réglée, raccords de 10 et 15 m, trottoir de 0,90 m au moins, réglable, qui tient lieu d'escalier (PS 13). Elle ne traverse ni voisin ni bâtiment ; l'autre issue est un escalier au bout opposé.
- **Hauteur** : celle à l'égout se mesure du plateau au sol fini, à l'aplomb de la façade. Si une limite est donnée et que le plateau haut est en retrait, le niveau bas descend de ce qu'il faut, tant que la rampe suit. Le recul des limites voisines est nul par défaut.
- **Terrain** : une bande cadastrée étroite entre la parcelle et la route ne barre pas l'accès ; le constat « Emprise hors de l'étude » nomme les parcelles touchées et la surface prise.
- **Coupe** : au droit de chaque portique, dessinée par le moteur ; l'écran et l'export AutoCAD montrent la même.
- **Export DXF** : chaque place à son altitude, niveau bas sur les calques au suffixe `_BAS`, mur sur `STR_MUR`, portiques numérotés, et une coupe par portique à droite du plan (`COU_*`). Le tableur donne les partis, l'ouvrage et les portiques. Pas de maquette IFC ni d'estimation pour ce type.

La hauteur d'étage est la plus basse qui laisse 2,20 m libres sous les poutres, ou celle qu'on règle si elle est plus haute.

Hypothèses d'esquisse, à remplacer par celles du bureau d'études : dalle de 0,20 m, poutres au 1/22 de la portée (0,40 m au moins), poteaux de 0,40 m (réglables), joint de dilatation tous les 25 m au plus, fouille de 0,15 m sous les poutres, fondations non dimensionnées.

## Valeurs par défaut

| Paramètre | Valeur | Source |
|---|---|---|
| Place | 2,50 × 5,00 m | usage courant PLU (minimum NF P 91-100 : 2,30 × 5,00) |
| Verdure autour du bassin | 2,00 m | bande verte d'accès et d'entretien autour du haut de talus, sans stationnement |
| Hauteur bassin de rétention | 1,50 m | talus 3 pour 1 : pied de talus à 3 × la hauteur du haut de talus |
| Noue entre rangées | aucune (0) ; 1 à 6 m | bande plantée entre les deux demi-rangées dos à dos de chaque rangée double ; elle allonge la période des rangées de sa largeur, reste un espace vert et est interrompue par les allées transversales et s'arrête là où le cœur s'arrête (elle ne déborde jamais sur la chaussée) ; elle est figurée en haricot allongé aux bouts arrondis (haut de talus en trait fort, barbules courtes de longueurs alternées vers l'intérieur, fond en un seul trait) et exportée sur le calque `PRJ_NOUES` ; une valeur entre 0 et 1 m équivaut à aucune noue, au-delà de 6 m à 6 m |
| Largeur d'allée | 6,00 m, double sens | usage courant PLU ; double sens à partir de 5,00 m (NF P 91-120, 5,50 m en NF P 91-100), sens unique en dessous |
| Largeur voie en sens unique | 5,00 m | NF P 91-100, places à 90° (2,80 m minimum pour une voie de circulation en NF P 91-120) |
| Largeur de l'entrée | 6,00 m | accès véhicules ; réglable (usage courant : 3,00 m minimum en sens unique, 5,00 à 6,00 m à double sens) |
| Largeur d'entrée du bâtiment | 3,00 m | seuil et couloir libre devant l'entrée (largeur) ; réglable |
| Place PMR | 3,30 × 5,00 m, 2 % (min. 1) | arrêté du 20 avril 2017 (ERP) |
| IRVE | 20 % pré-équipées, dont 2 % PMR (min. 1) | CCH L111-3-4, non résidentiel neuf |
| IRVE équipées | 1 point de charge par tranche de 20 places (5 %, min. 1), dont une PMR ; réglable | parkings de plus de 20 places, non résidentiel ouvert au public |

Tout est réglable dans la partie concernée. À vérifier selon le PLU et la destination du projet.

## Structure

```
src/geom.rs       vecteurs, quadrilatères, régions pair-impair, intervalles de bande exacts
src/region.rs     reculs par arête, obstacles, érosions (booléens robustes via la crate geo)
src/perimeter.rs  places en bordure, bords droits et courbes
src/rows.rs       optimisation orientation × décalage, découpe des rangées doubles, allées resserrées
src/finish.rs     connectivité depuis les accès, PMR, IRVE
src/circulation.rs réseau des voies, sens de circulation (typologies imposées comprises), flèches au sol
src/planted.rs    espaces plantés, arrondis en bordure de chaussée
src/occupation.rs occupation du sol : voirie, bâti
src/relief.rs     relief : altitudes, courbes de niveau, pente du terrain et des places
src/plateforme.rs sol nivelé du projet : cotes, pente, terre à déplacer et à retenir, écart avec la voie
src/terrasses.rs parc de surface en niveaux : murs, rampes, recherche de leur implantation et de celle de la rampe d'accès
src/comparatif.rs bilan d'un parc, pour comparer les types d'étude
src/acces.rs      rampe d'accès d'un parc de surface : tracé, largeurs, profil en long, murs
src/roulage.rs    places qu'une voiture atteint depuis les entrées, murs compris
src/proj.rs       projections Lambert-93 et CC (RGF93, GRS80)
src/dxf.rs        export DXF AutoCAD 2010 géoréférencé ; dxf/pente.rs : plan par niveau et coupes du parc en pente
src/giration/     simulateur de giration : véhicule (vehicle.rs), cinématique (kinematics.rs), bordures, murs et
                  limites (scene.rs), suivi de trajectoire (epure.rs), traces, enveloppes et conflits (sweep.rs),
                  A* hybride (planner.rs), test des places (places.rs), trait libre (sketch.rs), contrat JSON (api.rs)
src/ouvrage/      parking en ouvrage : normes sourcées, plateau et densité de trame, systèmes constructifs, arrivée par un étage
                  sur un versant, modèle BIM, écriture IFC4
src/scene.rs      scène 3D : le plan décrit en volumes typés, pour la vue 3D
src/pente/        parc en pente : lieu (terrain, route, limites), recherche de la position, parc (places, rampe, structure,
                  terre, hauteur), coupe, volumes de la vue 3D
src/dxf_template.dxf squelette AutoCAD (calques, types de ligne, blocs d'habillage)
src/symbols.json  symboles d'habillage (véhicules, arbres) et flèche au sol, partagés par l'interface et l'export
src/normes.rs     référentiel de règles commun : chaque valeur avec son unité et sa source
src/conformite.rs contrôle du plan fini : constats (conforme, écart, information) par règle
src/projet.rs     projet au format de l'interface, conversion en entrée du moteur, table des réglages
src/commandes.rs  commandes sur le projet (JSON), en transaction ; catalogue pour une IA
src/resume.rs     résumé du projet pour une IA : bilan, constats, objets désignés par leur rang, réglages
src/lib.rs        orchestration, union de parcelles, interface WebAssembly (JSON en entrée, JSON en sortie)
tests/quality.rs  invariants : aucun chevauchement, aucune place hors zone ou sans accès, quotas, 60 parcelles aléatoires,
                  flèches dans la chaussée, sens unique fortement connexe, bascule des voies par le squelette,
                  voies resserrées à la largeur sens unique, repères stables, sens de parcours imposé
tests/giration.rs véhicule, cinématique, scène, suivi, conflits ; recettes AASHTO P, NF P 91-100, Neufert
examples/giration.rs rendu SVG de contrôle d'un virage de la Peugeot 3008
examples/places_bench.rs test de toutes les places d'un scénario : durée et verdicts
examples/audit_aisle.rs  allée de 6 m entre places à 90° : verdict selon le véhicule, la marge et l'occupation
examples/audit_plan.rs   places d'un plan exporté de l'application : verdicts selon le diamètre lu, la marge et le véhicule
examples/audit_moves.rs  places d'un plan exporté : sens de marche de chaque tronçon, roues tournées à l'arrêt
examples/plan_bench.rs   toutes les places d'un plan exporté : verdicts, reprises, durée par place
examples/dxf.rs   export d'un scénario en DXF
examples/ifc.rs   export d'un scénario en IFC (scenarios/silo.json)
tests/ouvrage.rs  plateaux sans chevauchement ni poteau dans les allées (trois densités), identifiants stables, export IFC
tools/check_ifc.py validation d'un fichier IFC (ifcopenshell)
tests/conformite.rs constats de conformité, surface et ouvrage
tests/relief.rs   altitudes, courbes sur des terrains connus (versant, butte, col), limites de pente
tests/plateforme.rs calage, pente, volumes et hauteurs connus sur un versant régulier, anciens projets
tests/comparatif.rs bilans comparés d'un type de parc à l'autre
tests/arrivee.rs  silo sur un versant : passerelle, terre, niveau d'entrée, entrée qui glisse le long de la voie, scène
tests/acces.rs    rampe d'accès : profil, tracé, cotes, scène, exports, girations depuis la voie jusqu'aux allées
tests/roulage.rs  places derrière un mur ou un passage étroit, entrée dans une pointe
tests/terrasses.rs parcelles et pentes variées en deux et trois niveaux, cotes, places adaptées, girations sur la rampe
tests/pente.rs    parc en pente sur un versant connu : partis, rampe, terre vérifiée à la main, hauteur, recul, bande
                  cadastrée, coupes, export AutoCAD, scène 3D
tests/scene.rs    scène 3D : places, niveaux, ombrières et bassins du plan retrouvés en volumes
tests/projet.rs   projet : même entrée du moteur et même nombre de places que l'interface (tests/fixtures/projets.json)
tests/commandes.rs commandes : effets, refus, transaction, catalogue
tests/resume.rs   résumé : rangs des objets, bilan et constats du plan, plan passé par l'interface
web/app.html      squelette de la page (panneaux, menus)
web/style.css     styles
web/js/           scripts, assemblés dans l'ordre de leur numéro (moteur, données, historique, vue, rendu, calcul,
                  interaction, menus, paramètres, habillage, carte IGN, giration, export, nouveau projet, assistant, niveaux, relief, pente, vue 3D, parties, démarrage)
tools/page.py     source de la page : squelette, styles et scripts réunis
tools/bundle.py   assemble dist/index.html avec le moteur embarqué
tools/essais/     essais de la page dans Chrome : page locale (interface courante, moteur de la dernière page
                  compilée), projets de référence
tools/wrap_w2j.py repli JavaScript du moteur (wasm2js)
tools/symbols.py  génère src/symbols.json
tools/dxf_template.py génère src/dxf_template.dxf (ezdxf) avec les blocs de src/symbols.json
```

## Compiler

```sh
rustup target add wasm32-unknown-unknown
cargo test --release          # invariants de qualité
./build.sh                    # produit dist/index.html (wasm-opt utilisé s'il est installé)
```

Ouvrir `dist/index.html` dans un navigateur, ou le publier tel quel sur GitHub Pages.

## Assistant

Le bouton flottant sous le cadrage ouvre l'assistant : on décrit une modification, un modèle Claude l'applique par les commandes du moteur, puis rend compte des places et de la conformité. Chaque action s'annule comme un geste.

- La clé d'API est celle de l'utilisateur. Elle reste dans le navigateur (mémorisée sur demande seulement) et les demandes partent directement vers l'API d'Anthropic, avec le résumé du projet.
- Trois outils sont donnés au modèle : `lire_projet` (résumé du moteur), `appliquer_commandes` (transaction), `annuler`. Le catalogue des commandes accompagne chaque demande.
- `tools/essais/essai_assistant.py` rejoue la boucle dans Chrome avec une API simulée.

## Publication

La page compilée n'est pas versionnée. Le flux `.github/workflows/compiler.yml` lance les tests rapides et compile la page à chaque poussée :

- sur une branche de travail, il pousse la page sur la branche `compile/<branche>` (un seul commit, réécrit à chaque fois), pour l'essayer : `git show origin/compile/<branche>:index.html` ;
- sur `main`, il publie la page sur GitHub Pages (source « GitHub Actions »), puis déplace le tag `deploye` sur le commit publié.

Les tests longs (`cargo test --release -- --ignored`) tournent dans une tâche à part.

Scénarios de contrôle : `cargo run --release --example run -- scenarios/ruisseau.json sortie.json`, puis `python3 tools/render.py sortie.json plan.png`.

**Sélection et suppression** : un élément sélectionné (sommet, accès, bâtiment, espace vert, bassin, zone non aedificandi) porte une petite icône de suppression à proximité ; sur un sommet d'objet, elle retire ce sommet (au moins trois sommets restent), sinon l'objet entier. La barre d'actions apparaît pour une parcelle cadastrale (Étudier, Ajouter à l'étude), un bâtiment (forme en L, pivoter), la dalle, un escalier et la position d'un parc en pente (placement automatique). Toutes les icônes, sur le plan comme dans les menus, ont la taille de celle des accès (18 px).

**Boutons d'un segment** (survol ou toucher d'un contour) : « + » ajoute un sommet au milieu, le **rond** du centre déplace le segment entier en le glissant (ses deux sommets suivent, les autres restent), et le dernier bouton arrondit un segment droit (icône d'arc) ou redresse un segment courbe (icône de ligne, bouton plein). Le segment réglé est surligné. Un côté se règle dès qu'il fait 20 pixels à l'écran ; au doigt, les boutons sont plus grands et le côté se touche à 22 pixels près. Sur la limite de parcelle, ils sont posés côté extérieur, à côté du segment, hors des poignées de recul et des places, ou à l'intérieur si un panneau couvre l'extérieur. Les accès que l'application pose elle-même (exemples, parcelle tracée ou étudiée, menu Ajouter) sont au tiers de leur limite (au menu Ajouter : aux deux tiers si un accès y est déjà, puis au droit du centre de la vue), pour ne pas se superposer à ces boutons ; un accès glissé reste où on le pose.
