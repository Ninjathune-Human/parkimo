//! Parc de surface en niveaux : un ou deux murs coupent la parcelle le long des courbes de niveau, et
//! une rampe droite, logée dans un décroché du mur, relie chaque niveau au suivant.
//!
//! Le décroché laisse chaque bout de la rampe s'ouvrir de plain-pied : sa tête sur le niveau haut, son
//! pied sur le niveau bas. L'implantation est cherchée en comptant les places de chaque plan.

use crate::acces::{self, Acces, Trace};
use crate::geom::{rotate_rings, strip_intervals, v2, Quad, Region, V2};
use crate::model::{Params, Site, P2};
use crate::normes::{longueur_rampe, nf, pente_rampe};
use crate::plateforme::Terrain;
use crate::region;
use geo::{BooleanOps, MultiPolygon};
use serde::{Deserialize, Serialize};

/// Épaisseur montrée d'un mur de soutènement (hypothèse de représentation).
pub const MUR: f64 = 0.30;
/// Palier à chaque bout d'une rampe : dans l'axe d'une voie qui longe le mur, ou décalé de la voie par
/// une rangée de places.
const PALIER: [f64; 2] = [9.0, 7.0];
/// Largeur d'un palier, d'un mur à l'autre : une voiture y fait demi-tour sans reprise. Son coin avant
/// décrit un cercle de 5,97 m de rayon (`giration::Vehicle::peugeot_3008`), plus 0,50 m de jeu.
const DEMI_TOUR: f64 = 13.0;
/// Places qu'on accepte de perdre pour que le trafic d'une rampe ne fasse pas demi-tour.
const PRIX_DEMI_TOUR: usize = 2;
/// Terre déplacée en plus ou en moins qu'une place justifie (m³) : hypothèse, de l'ordre du coût d'une place de surface.
const PRIX_PLACE: f64 = 250.0;
/// Surface d'une place avec sa part d'allée (m²).
const SURFACE_PLACE: f64 = 25.0;
/// En dessous de ce dénivelé, une rampe ne vaut pas la place qu'elle prend.
const DENIVELE_MIN: f64 = 1.0;
/// Demi-largeur d'une rampe à double sens, entre murs.
const DEMI: f64 = nf::VOIE_DROITE_DOUBLE_SENS.v / 2.0;
/// Au-delà de toute parcelle.
const LOIN: f64 = 1e4;
const SOMMET: f64 = nf::RAYON_SOMMET_MIN.v;
const PIED: f64 = nf::RAYON_PIED_MIN.v;

/// Séparation entre deux niveaux : un mur, et la rampe qui le franchit.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Coupe {
    /// Milieu de la rampe, ou point du mur s'il n'y en a pas.
    pub o: P2,
    /// Vers l'amont, et le long du mur dans le sens de la descente.
    pub amont: P2,
    pub sens: P2,
    /// Longueur horizontale de la rampe ; 0 : pas de rampe, chaque niveau a son entrée.
    pub l: f64,
    /// Une voie longe le mur, au lieu de places, sur le niveau haut, sur le niveau bas.
    pub voies: [bool; 2],
}

fn pt(p: P2) -> V2 {
    v2(p[0], p[1])
}

impl Coupe {
    fn pt(&self, x: f64, y: f64) -> V2 {
        pt(self.o) + pt(self.sens) * x + pt(self.amont) * y
    }

    /// Position d'un point : le long du mur dans le sens de la descente, et vers l'amont.
    pub fn local(&self, p: V2) -> (f64, f64) {
        ((p - pt(self.o)).dot(pt(self.sens)), (p - pt(self.o)).dot(pt(self.amont)))
    }

    fn rect(&self, x: [f64; 2], y: [f64; 2]) -> Quad {
        let ([a, b], [c, d]) = ([x[0].min(x[1]), x[0].max(x[1])], [y[0].min(y[1]), y[0].max(y[1])]);
        Quad([self.pt(a, c), self.pt(b, c), self.pt(b, d), self.pt(a, d)])
    }

    pub fn a_rampe(&self) -> bool {
        self.l > 0.0
    }

    /// Axe des murs, de part et d'autre de la rampe.
    pub fn ecart(&self) -> f64 {
        if self.a_rampe() { DEMI + MUR / 2.0 } else { 0.0 }
    }

    /// Du côté amont du mur ? Le mur passe sous le palier haut, et au-dessus du palier bas.
    pub fn dessus(&self, p: V2) -> bool {
        let (x, y) = self.local(p);
        y > if x < 0.0 { -self.ecart() } else { self.ecart() }
    }

    /// Abscisse sur la rampe depuis sa tête, pour un point qui s'y trouve.
    pub fn abscisse(&self, p: V2) -> Option<f64> {
        let (x, y) = self.local(p);
        let s = x + self.l / 2.0;
        (self.a_rampe() && y.abs() < DEMI + 0.01 && s > -0.01 && s < self.l + 0.01).then(|| s.clamp(0.0, self.l))
    }

    pub fn rampe(&self) -> Option<Quad> {
        self.a_rampe().then(|| self.rect([-self.l / 2.0, self.l / 2.0], [-DEMI, DEMI]))
    }

    /// Tête et pied de la rampe.
    pub fn bouts(&self) -> [V2; 2] {
        [self.pt(-self.l / 2.0, 0.0), self.pt(self.l / 2.0, 0.0)]
    }

    /// Paliers haut et bas, sans place, chacun jusqu'à la voie de son niveau.
    pub fn paliers(&self, p: &Params) -> Vec<Quad> {
        if !self.a_rampe() {
            return Vec::new();
        }
        let (b, [haut, bas], [lh, lb]) = (self.l / 2.0, self.largeurs(p), self.longueurs());
        vec![self.rect([-b - lh, -b], [-DEMI, haut]), self.rect([b, b + lb], [-bas, DEMI])]
    }

    /// Du milieu de la rampe au bord opposé de la voie de chaque niveau, qui longe la rampe ou les places
    /// posées contre elle : le palier va d'un bord à l'autre, on y fait demi-tour.
    fn largeurs(&self, p: &Params) -> [f64; 2] {
        let places = if p.perimeter { p.row_d() } else { 0.0 };
        self.voies.map(|v| (self.ecart() + MUR / 2.0 + if v { 0.0 } else { places } + p.row_aisle()).max(DEMI_TOUR - DEMI))
    }

    /// Longueurs des paliers haut et bas.
    fn longueurs(&self) -> [f64; 2] {
        self.voies.map(|v| PALIER[v as usize])
    }

    /// Bandes sans place au pied des murs que longe une voie.
    pub fn bords(&self) -> Vec<Quad> {
        let (b, y0) = if self.a_rampe() { (self.l / 2.0, self.ecart()) } else { (0.0, 0.0) };
        let y1 = MUR / 2.0 + 0.5;
        let cote = |s: f64| [self.rect([-LOIN * s, -b * s], [-y0 * s, (y1 - y0) * s]), self.rect([-b * s, LOIN * s], [y0 * s, (y0 + y1) * s])];
        [1.0, -1.0].into_iter().zip(self.voies).filter(|x| x.1).flat_map(|(s, _)| cote(s)).collect()
    }

    /// Au-delà du mur, sur la profondeur `d` : ce que la zone de circulation d'un niveau gagne quand une voie longe le mur.
    fn au_dela(&self, dessus: bool, d: f64) -> [Quad; 2] {
        let (s, b, y0) = (if dessus { 1.0 } else { -1.0 }, self.l / 2.0, self.ecart());
        let f = MUR / 2.0 + 0.01;
        [self.rect([-LOIN * s, -b * s], [(-y0 - d - 1.0) * s, (-y0 + f) * s]), self.rect([-b * s - 0.01 * s, LOIN * s], [(y0 - d - 1.0) * s, (y0 + f) * s])]
    }

    /// Axes des murs : du côté amont de la rampe jusqu'au bout du niveau bas, et du bout du niveau haut
    /// jusqu'au pied de la rampe ; coupés à un contour.
    pub fn murs(&self, contour: &[V2]) -> Vec<[V2; 2]> {
        let (b, e) = (self.l / 2.0, self.ecart());
        let lignes = if self.a_rampe() { vec![(e, [-b, f64::MAX]), (-e, [f64::MIN, b])] } else { vec![(0.0, [f64::MIN, f64::MAX])] };
        let anneaux = [contour.iter().map(|&p| { let (x, y) = self.local(p); v2(x, y) }).collect::<Vec<_>>()];
        let mut x = Vec::new();
        lignes
            .into_iter()
            .flat_map(|(y, [a, c])| {
                strip_intervals(&anneaux, y, y, &mut x);
                x.iter().map(|&(p, q)| (p.max(a), q.min(c))).filter(|(p, q)| q - p > 0.05).map(|(p, q)| [self.pt(p, y), self.pt(q, y)]).collect::<Vec<_>>()
            })
            .collect()
    }

    /// Emprises où rien ne se pose : les murs, prolongés au-delà de la parcelle, et la rampe.
    pub fn emprises(&self) -> Vec<Quad> {
        let (b, e, m) = (self.l / 2.0, self.ecart(), MUR / 2.0);
        match self.rampe() {
            Some(r) => vec![r, self.rect([-b, LOIN], [e - m, e + m]), self.rect([-LOIN, b], [-e - m, -e + m])],
            None => vec![self.rect([-LOIN, LOIN], [-m, m])],
        }
    }

    /// Dénivelé que la rampe franchit à la pente `p`.
    pub fn denivele(&self, p: f64) -> f64 {
        denivele(self.l, p)
    }

    /// Pente de la rampe pour un dénivelé `h`, raccords compris.
    pub fn pente(&self, h: f64) -> f64 {
        pente_rampe(h, self.l, SOMMET, PIED).max(h / self.l)
    }

    /// Descente depuis la tête, à l'abscisse `s`, pour un dénivelé `h`.
    pub fn descente(&self, s: f64, h: f64) -> f64 {
        let p = self.pente(h);
        if longueur_rampe(h, p, SOMMET, PIED) > self.l + 1e-6 {
            return h * s / self.l; // trop raide pour des raccords : une droite
        }
        if s < SOMMET * p {
            s * s / (2.0 * SOMMET)
        } else if s > self.l - PIED * p {
            h - (self.l - s).powi(2) / (2.0 * PIED)
        } else {
            p * (s - SOMMET * p / 2.0)
        }
    }
}

/// Zone de circulation et cœur d'un parc en niveaux : la zone stationnable moins la profondeur des
/// places, sauf le long des murs que longe une voie.
pub fn bande(b: &MultiPolygon<f64>, coupes: &[Coupe], acces: Option<&Trace>, d: f64) -> MultiPolygon<f64> {
    let morceaux = b.0.iter().flat_map(|p| {
        let seul = MultiPolygon::new(vec![p.clone()]);
        let k = p.exterior().0.first().map_or(0, |c| niveau(coupes, v2(c.x, c.y)));
        let voisins = [k.checked_sub(1).map(|i| (i, false)), (k < coupes.len()).then_some((k, true))];
        let mut ouverts: Vec<Quad> = voisins.into_iter().flatten().filter(|&(i, dessus)| coupes[i].voies[!dessus as usize]).flat_map(|(i, dessus)| coupes[i].au_dela(dessus, d)).collect();
        if let Some(t) = acces.filter(|t| t.acces.voie && niveau(coupes, t.bout()) == k) {
            ouverts.extend(t.emprise(MUR + 0.01));
        }
        if ouverts.is_empty() {
            return region::erode(&seul, d).0;
        }
        region::erode(&seul.union(&crate::mp_of_quads(&ouverts)), d).intersection(&seul).0
    });
    MultiPolygon::new(morceaux.collect())
}

/// Contour en plan d'un mur, de part et d'autre de son axe.
pub fn contour_mur(axe: &[[f64; 4]]) -> Vec<P2> {
    let p: Vec<V2> = axe.iter().map(|p| v2(p[0], p[1])).collect();
    let n = p.len();
    if n < 2 {
        return Vec::new();
    }
    let normale = |i: usize| (p[(i + 1).min(n - 1)] - p[i.saturating_sub(1)]).norm().left() * (MUR / 2.0);
    (0..n).map(|i| p[i] + normale(i)).chain((0..n).rev().map(|i| p[i] - normale(i))).map(|p| [p.x, p.y]).collect()
}

fn denivele(l: f64, p: f64) -> f64 {
    (p * (l - (SOMMET + PIED) * p / 2.0)).max(0.0)
}

/// Rang du niveau sous un point, 0 pour le plus haut.
pub fn niveau(coupes: &[Coupe], p: V2) -> usize {
    coupes.iter().filter(|c| !c.dessus(p)).count()
}

/// Ce qui se choisit pour un mur : sa position, le sens de la descente, la part du jeu laissée à la
/// rampe du côté de l'origine, et une voie ou des places à son pied, au-dessus et au-dessous.
#[derive(Clone, Copy, Debug)]
struct Choix {
    y: f64,
    sens: f64,
    part: f64,
    voies: [bool; 2],
}

/// Chaque niveau a des places ; leur nombre, moins ce que coûtent les demi-tours ; les places si tout était relié.
type Valeur = (bool, usize, usize);

struct Recherche<'a> {
    site: Site,
    terrain: Terrain<'a>,
    /// Le long des courbes, et vers l'amont.
    e: V2,
    u: V2,
    /// Zone stationnable, dans ce repère.
    zone: Vec<Vec<V2>>,
    entrees: Vec<Quad>,
    /// La même zone dans le repère du plan, et la parcelle.
    dedans: Region,
    parcelle: Region,
}

impl Recherche<'_> {
    /// Murs et rampes selon `choix`, le plus haut d'abord ; `None` si une rampe ne tient pas.
    fn monter(&self, choix: &[Choix]) -> Option<Vec<Coupe>> {
        let g = &self.site.plateforme;
        let point = |x: f64, y: f64| { let p = self.e * x + self.u * y; [p.x, p.y] };
        let mut x = Vec::new();
        let mut jeux = Vec::new();
        let mut coupes: Vec<Coupe> = Vec::new();
        for c in choix {
            let au_dessus = |q: &Quad| (q.0[0] + q.0[1]).dot(self.u) * 0.5 > c.y;
            let libre = self.entrees.iter().any(au_dessus) && !self.entrees.iter().all(au_dessus);
            let mut coupe = Coupe { o: point(0.0, c.y), amont: [self.u.x, self.u.y], sens: [self.e.x * c.sens, self.e.y * c.sens], l: 0.0, voies: c.voies };
            if !libre {
                let mut libre = |y0: f64, y1: f64| {
                    strip_intervals(&self.zone, y0, y1, &mut x);
                    x.iter().copied().max_by(|p, q| (p.1 - p.0).total_cmp(&(q.1 - q.0)))
                };
                coupe.l = 1.0; // une rampe, dont la longueur reste à trouver
                let ([haut, bas], [lh, lb]) = (coupe.largeurs(&self.site.params), coupe.longueurs());
                let ((a, b), dessus, dessous) = (libre(c.y - DEMI - MUR, c.y + DEMI + MUR)?, libre(c.y - DEMI, c.y + haut)?, libre(c.y - bas, c.y + DEMI)?);
                let (a, b) = if c.sens > 0.0 { (a.max(dessus.0) + lh, b.min(dessous.1) - lb) } else { (a.max(dessous.0) + lb, b.min(dessus.1) - lh) };
                if b - a < 1.0 {
                    return None;
                }
                (coupe.o, coupe.l) = (point((a + b) / 2.0, c.y), b - a);
                jeux.push((a, b));
            } else {
                jeux.push((0.0, 0.0));
            }
            coupes.push(coupe);
        }
        // La longueur de chaque rampe suit du dénivelé entre ses deux niveaux.
        let naturel = self.terrain.bases(g, &coupes, None, false);
        let bases = self.terrain.bases(g, &coupes, None, true);
        let chutes: Vec<[f64; 2]> = coupes.iter().enumerate().map(|(k, c)| [&bases, &naturel].map(|b| self.terrain.chute(b, c, k).abs())).collect();
        for (((c, [h, voulu]), (a, b)), choix) in coupes.iter_mut().zip(chutes).zip(jeux).zip(choix).filter(|x| x.0 .0 .0.a_rampe()) {
            if h < DENIVELE_MIN.min(voulu - 0.02) {
                return None;
            }
            c.l = ((longueur_rampe(h, g.rampe, SOMMET, PIED) * 10.0).ceil() / 10.0).min(b - a);
            c.o = point(a + (b - a - c.l) * choix.part + c.l / 2.0, choix.y);
        }
        // Ni une entrée sur un mur, ni un palier sur le mur ou la rampe d'à côté.
        let paliers: Vec<Vec<Quad>> = coupes.iter().map(|c| c.paliers(&self.site.params)).collect();
        let gene = |(k, c): (usize, &Coupe)| c.emprises().iter().any(|q| self.entrees.iter().chain(paliers.iter().enumerate().filter(|x| x.0 != k).flat_map(|x| x.1)).any(|e| q.overlaps(e)));
        (!coupes.iter().enumerate().any(gene)).then_some(coupes)
    }

    /// Hauteur de la voie au-dessus du niveau de l'entrée, sans rampe d'accès.
    fn ecart_a_la_voie(&self, coupes: &[Coupe]) -> Option<f64> {
        let (p, voie) = *self.terrain.acces.first()?;
        let bases = self.terrain.bases(&self.site.plateforme, coupes, None, true);
        Some(voie - bases[niveau(coupes, p)] - self.terrain.montee.dot(p))
    }

    /// Un écart que l'entrée ne rattrape pas avant la voie du parc : 5 % sur 4 m, puis 18 %.
    fn acces_requis(&self, coupes: &[Coupe]) -> bool {
        let p = &self.site.params;
        let s = self.site.entries.first().and_then(|e| self.site.setbacks.get(e.edge)).copied().unwrap_or(0.0) + if p.perimeter { p.row_d() } else { 0.0 };
        let rattrape = nf::PENTE_DEBOUCHE_MAX.v * s.min(nf::LONGUEUR_DEBOUCHE.v) + nf::PENTE_RAMPE_MAX.v * (s - nf::LONGUEUR_DEBOUCHE.v).max(0.0);
        self.ecart_a_la_voie(coupes).is_some_and(|h| h.abs() > rattrape)
    }

    /// Rampes d'accès qui tiennent avec ce découpage, et ce que chacune laisse à rattraper en relevant ou en baissant le niveau (m).
    fn acces(&self, coupes: &[Coupe]) -> Vec<(Acces, f64)> {
        let (g, params) = (&self.site.plateforme, &self.site.params);
        let Some((_, d0)) = acces::entree(&self.site) else { return Vec::new() };
        let bases = self.terrain.bases(g, coupes, None, true);
        // Directions : tout droit, le long des murs, le long des grands côtés de la parcelle.
        let mut sens = vec![d0, self.e, -self.e];
        let contour = &self.site.parcel;
        for i in 0..contour.len() {
            let c = pt(contour[(i + 1) % contour.len()]) - pt(contour[i]);
            if c.len() > 10.0 {
                sens.extend([c.norm(), -c.norm()]);
            }
        }
        let mut uniques: Vec<V2> = Vec::new();
        for d in sens {
            if d.dot(d0) > -0.3 && uniques.iter().all(|v| v.dot(d) < 0.995) {
                uniques.push(d);
            }
        }
        let emprises: Vec<Quad> = coupes.iter().flat_map(|c| c.emprises().into_iter().chain(c.paliers(params))).collect();
        let gene = |q: &Quad| emprises.iter().any(|e| e.overlaps(q));
        let recul = self.site.entries.first().and_then(|e| self.site.setbacks.get(e.edge)).copied().unwrap_or(0.0);
        let trace = |l1: f64, d: V2, l: f64, cote: f64, voie: bool| Trace::new(&self.site, Acces { l1, sens: [d.x, d.y], l, cote, voie });
        let montant = |t: &Trace| self.terrain.montant(&bases, t, niveau(coupes, t.bout()));
        let mut out = Vec::new();
        for (i, d) in uniques.iter().enumerate() {
            let virage = d0.cross(*d).atan2(d0.dot(*d)).abs();
            let arc = if virage < 0.02 { 0.0 } else { acces::RAYON * virage };
            for l1 in (0..if i == 0 { 1 } else { 12 }).map(|k| 4.0 + 2.0 * k as f64) {
                // La longueur suit l'écart au bout de la rampe.
                let Some((h, perte)) = trace(l1, *d, l1 + arc + 20.0, 1.0, true).map(|t| (montant(&t), t.acces.l - t.portee())) else { continue };
                let voulue = ((acces::longueur(h.abs(), g.rampe, h < 0.0) + perte) * 2.0).ceil() / 2.0;
                let Some(t) = trace(l1, *d, voulue.max(l1 + arc), 1.0, true) else { continue };
                // Elle s'arrête avant ce qui la gêne ; à l'entrée, elle traverse le recul.
                let tient = |(i, q): (usize, &Quad)| {
                    let s = t.pas * i as f64;
                    let dans = if s <= recul + 1.0 { s < 1.5 || self.parcelle.contains_quad(q, 0.05) } else { self.dedans.contains_quad(q, 0.05) };
                    dans && !gene(q)
                };
                let libre = t.pas * t.emprise(MUR).iter().enumerate().take_while(|x| tient(*x)).count() as f64;
                for (cote, voie) in [(1.0, true), (1.0, false), (-1.0, true), (-1.0, false)] {
                    let mut l = if libre >= voulue - 1e-6 { voulue } else { libre.floor() };
                    while l >= (l1 + arc).max(8.0) {
                        let Some(t) = trace(l1, *d, l, cote, voie) else { break };
                        let palier = t.palier(params);
                        if self.dedans.contains_quad(&palier, 0.05) && !gene(&palier) {
                            let h = montant(&t);
                            out.push((t.acces, (h.abs() - acces::denivele(t.portee(), g.rampe, h < 0.0)).max(0.0)));
                            break;
                        }
                        l -= 1.0;
                    }
                }
            }
        }
        out
    }

    /// `sure` : sans les places qu'une voiture n'atteint pas ; plus long, et jamais plus.
    fn valeur(&mut self, coupes: &[Coupe], sure: bool) -> Valeur {
        self.site.params.rouler = sure;
        self.site.coupes = coupes.to_vec();
        let lay = crate::solve_flow(&self.site, None, Vec::new());
        let milieu = |q: &[P2; 4]| q.iter().fold(v2(0.0, 0.0), |s, p| s + pt(*p) * 0.25);
        let mut garnis = vec![false; coupes.len() + 1];
        lay.stalls.iter().for_each(|s| garnis[niveau(coupes, milieu(&s.q))] = true);
        // On arrive par une entrée, puis par la rampe d'avant. À côté de la rampe, il faut faire demi-tour.
        let entree = match self.site.acces.and_then(|a| Trace::new(&self.site, a)) {
            Some(t) => Some(t.bout()),
            None => self.entrees.first().map(|q| (q.0[0] + q.0[1]) * 0.5),
        };
        let rang = entree.map_or(0, |p| niveau(coupes, p));
        let a_cote = |k: usize| {
            let descend = k >= rang;
            let avant = if k == rang || k + 1 == rang { entree } else { Some(if descend { coupes[k - 1].bouts()[1] } else { coupes[k + 1].bouts()[0] }) };
            avant.is_some_and(|p| { let (x, b) = (coupes[k].local(p).0, coupes[k].l / 2.0); if descend { x > -b } else { x < b } })
        };
        let demi_tours = (0..coupes.len()).filter(|&k| coupes[k].a_rampe() && a_cote(k)).count();
        let m = &lay.metrics;
        (garnis.iter().all(|g| *g), m.stalls.saturating_sub(PRIX_DEMI_TOUR * demi_tours), m.stalls + m.removed_unreachable)
    }
}

/// Ce que le calcul pose avant le plan : murs et rampes entre niveaux, rampe d'accès, et ce qui n'a pas tenu.
#[derive(Default)]
pub struct Pose {
    pub coupes: Vec<Coupe>,
    pub acces: Option<Acces>,
    pub avis: Vec<&'static str>,
}

/// Murs et rampes d'un parc de surface ; rien pour un ouvrage, ou sans relief.
pub fn chercher(site: &Site) -> Pose {
    let g = &site.plateforme;
    let n = g.niveaux.clamp(1, 3) as usize;
    let ouvrage = site.ouvrage.as_ref().is_some_and(|o| o.actif) || site.pente.as_ref().is_some_and(|o| o.actif);
    let terrain = site.relief.as_ref().filter(|_| (n > 1 || g.acces) && !ouvrage).and_then(|r| Terrain::nouveau(site, r, site.params.angle.unwrap_or(0.0)));
    let Some(terrain) = terrain else { return Pose::default() };
    if site.tenir && site.coupes.len() + 1 == n {
        return Pose { coupes: site.coupes.clone(), acces: site.acces.filter(|_| g.acces), avis: Vec::new() };
    }
    let u = if terrain.pente.len() > 1e-6 { terrain.pente.norm() } else { v2(0.0, 1.0) };
    let e = v2(u.y, -u.x);
    // Calcul rapide pour comparer : rangées cherchées autour de la direction du mur.
    let mut nu = Site { relief: None, coupes: Vec::new(), acces: None, ..site.clone() };
    (nu.params.quick, nu.params.compter, nu.params.rouler) = (true, true, false);
    nu.params.angle_hint = Some(e.y.atan2(e.x).to_degrees());
    let Some(z) = region::build(&nu) else { return Pose::default() };
    let entrees = crate::entry_quads(&nu, &z.parcel, z.parcel_sign);
    let libre = region::rings_of(&z.b, 15.0);
    let zone = rotate_rings(&libre, e.x, -e.y);
    let mut r = Recherche { site: nu, terrain, e, u, zone, entrees, dedans: Region::new(libre), parcelle: Region::new(vec![z.parcel.clone()]) };
    let aire = region::mp_area(&z.b);
    let mut avis = Vec::new();
    let mut plans = if n > 1 { niveaux(&mut r, n, aire) } else { Vec::new() };
    if plans.is_empty() {
        if n > 1 {
            avis.push("Pas la place de ces niveaux et de leurs rampes : la parcelle reste sur un seul");
        }
        plans.push(Vec::new());
    }
    if !(g.acces && r.acces_requis(&plans[0])) {
        return Pose { coupes: plans.swap_remove(0), acces: None, avis };
    }
    // La rampe d'accès prend de la place au plan ; trop courte, elle oblige à relever ou à baisser le niveau.
    let sans = r.valeur(&plans[0], false).1 as f64;
    let prix = |manque: f64| manque * aire / PRIX_PLACE;
    // Le mieux qu'on puisse attendre : la terre en plus, et la moitié au moins des places que couvre la rampe.
    let espoir = |manque: f64, a: &Acces| sans - prix(manque) - 0.5 * a.l * nf::VOIE_DROITE_DOUBLE_SENS.v / SURFACE_PLACE;
    // Une rampe par découpage, celle qui promet le plus, puis les autres pour les trois où elle a le mieux réussi.
    plans.truncate(40);
    let mut essais: Vec<Vec<(f64, Acces, f64)>> = plans.iter().map(|c| r.acces(c).into_iter().map(|(a, m)| (espoir(m, &a), a, prix(m))).collect()).collect();
    essais.iter_mut().for_each(|e| e.sort_by(|a, b| b.0.total_cmp(&a.0)));
    let mut mieux: Option<((bool, f64), usize, Acces)> = None;
    let mut essayer = |k: usize, e: &(f64, Acces, f64), mieux: &mut Option<((bool, f64), usize, Acces)>| {
        let mut v = (false, f64::MIN);
        // Rien à attendre d'un espoir déjà dépassé.
        if mieux.as_ref().is_some_and(|x| x.0 .0 && e.0 < x.0 .1) {
            return v;
        }
        r.site.acces = Some(e.1);
        for sure in [false, true] {
            let x = r.valeur(&plans[k], sure);
            v = (x.0, x.1 as f64 - e.2);
            if !mieux.as_ref().is_none_or(|m| (v.0 && !m.0 .0) || (v.0 == m.0 .0 && v.1 > m.0 .1 + 1e-9)) {
                break;
            }
            if sure {
                *mieux = Some((v, k, e.1));
            }
        }
        v
    };
    let mut premiers: Vec<((bool, f64), usize)> = essais.iter().enumerate().filter_map(|(k, e)| Some((essayer(k, e.first()?, &mut mieux), k))).collect();
    premiers.sort_by(|a, b| b.0 .0.cmp(&a.0 .0).then(b.0 .1.total_cmp(&a.0 .1)));
    for &(_, k) in premiers.iter().take(3) {
        for e in essais[k].iter().skip(1).take(40) {
            essayer(k, e, &mut mieux);
        }
    }
    match mieux.filter(|m| m.0 .0) {
        Some((_, k, acces)) => Pose { coupes: plans.swap_remove(k), acces: Some(acces), avis },
        None => {
            avis.push("Pas la place d'une rampe d'accès : l'écart avec la voie reste à rattraper");
            Pose { coupes: plans.swap_remove(0), acces: None, avis }
        }
    }
}

/// Découpages en `n` niveaux, du meilleur au moins bon.
fn niveaux(r: &mut Recherche, n: usize, aire: f64) -> Vec<Vec<Coupe>> {
    let (bas, haut) = r.zone.iter().flatten().fold((f64::MAX, f64::MIN), |(a, b), p| (a.min(p.y), b.max(p.y)));
    // Autour d'un partage égal de la pente, un mur après l'autre : d'abord à grands pas, puis autour du
    // meilleur. À places égales, le partage le plus régulier.
    let part = (haut - bas) / n as f64;
    let egal = |k: usize| haut - part * (k + 1) as f64;
    let pas = (part / 12.0).min(1.0);
    let depart: Vec<Choix> = (0..n - 1).map(|k| Choix { y: egal(k), sens: if k == 0 { 1.0 } else { -1.0 }, part: 0.0, voies: [true; 2] }).collect();
    type Vu = ((Valeur, f64), Vec<Choix>, Vec<Coupe>);
    let mut vus: Vec<Vu> = Vec::new();
    let mut essayer = |choix: Vec<Choix>, mieux: &mut Option<Vu>| {
        let coupes = r.monter(&choix)?;
        let decale: f64 = choix.iter().enumerate().map(|(k, c)| (c.y - egal(k)).abs()).sum();
        let devant = |v: Valeur| mieux.as_ref().is_none_or(|m| v > m.0 .0 || (v == m.0 .0 && decale < m.0 .1 - 1e-9));
        let mut valeur = r.valeur(&coupes, false);
        let mut gagne = devant(valeur);
        if gagne {
            valeur = r.valeur(&coupes, true);
            gagne = devant(valeur);
        }
        let vu = ((valeur, decale), choix, coupes);
        if gagne {
            *mieux = Some(vu.clone());
        }
        vus.push(vu);
        Some(valeur)
    };
    let mut mieux: Option<Vu> = None;
    // Une petite parcelle se calcule vite, et un mètre y change plus de choses.
    let (retenues, passes) = match aire {
        a if a < 6000.0 => (16, 2),
        a if a < 12000.0 => (8, 2),
        _ => (5, 1),
    };
    for k in (0..if n == 3 { passes } else { 1 }).flat_map(|_| 0..n - 1) {
        let base = mieux.as_ref().map_or(depart.clone(), |m| m.1.clone());
        // Au milieu, toutes les façons de poser la rampe ; plus haut et plus bas, les meilleures seulement.
        let mut facons: Vec<(Option<Valeur>, Choix)> = Vec::new();
        for sens in [1.0, -1.0] {
            for part in [0.0, 1.0] {
                for voies in [[true, true], [true, false], [false, true], [false, false]] {
                    let mut c = base.clone();
                    c[k] = Choix { y: egal(k), sens, part, voies };
                    facons.push((essayer(c.clone(), &mut mieux), c[k]));
                }
            }
        }
        facons.sort_by_key(|f| std::cmp::Reverse(f.0));
        let retenues = if mieux.as_ref().is_some_and(|m| m.0 .0 .0) { retenues } else { facons.len() };
        for j in [-4.0, -2.0, 2.0, 4.0] {
            for (_, f) in facons.iter().take(retenues) {
                let mut c = base.clone();
                c[k] = Choix { y: egal(k) + pas * j, ..*f };
                essayer(c, &mut mieux);
            }
        }
        let Some(centre) = mieux.as_ref().map(|m| m.1.clone()) else { continue };
        for (dy, part) in [(-1.0, None), (1.0, None), (0.0, Some(0.5))] {
            let mut c = centre.clone();
            c[k].y += pas * dy;
            c[k].part = part.unwrap_or(c[k].part);
            essayer(c, &mut mieux);
        }
    }
    vus.retain(|m| m.0 .0 .0);
    vus.sort_by(|a, b| b.0 .0.cmp(&a.0 .0).then(a.0 .1.total_cmp(&b.0 .1)));
    let mut plans: Vec<Vec<Coupe>> = Vec::new();
    for (.., coupes) in vus {
        if !plans.contains(&coupes) {
            plans.push(coupes);
        }
    }
    plans
}
