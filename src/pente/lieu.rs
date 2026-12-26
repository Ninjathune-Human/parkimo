//! Le lieu : terrain, route d'accès, limites du parc.

use super::{esquisse, Pente, TronconIn, VoisinIn};
use crate::geom::{clean_ring, signed_area, v2, Region, V2};
use crate::model::Site;
use crate::normes::nf;
use crate::relief::Relief;
use std::cell::Cell;

/// Point d'une ligne brisée le plus proche de `p` : distance, position, rang de son segment.
pub fn plus_pres(p: V2, l: &[V2]) -> (f64, V2, usize) {
    let (mut d2, mut q, mut k) = (f64::INFINITY, p, 0);
    for (i, w) in l.windows(2).enumerate() {
        let ab = w[1] - w[0];
        let t = ((p - w[0]).dot(ab) / ab.dot(ab).max(1e-12)).clamp(0.0, 1.0);
        let r = w[0] + ab * t;
        let e = (p - r).dot(p - r);
        if e < d2 {
            (d2, q, k) = (e, r, i);
        }
    }
    (d2.sqrt(), q, k)
}

/// Abscisses cumulées d'une ligne brisée.
pub fn abscisses(l: &[V2]) -> Vec<f64> {
    let mut s = vec![0.0];
    for w in l.windows(2) {
        s.push(s[s.len() - 1] + (w[1] - w[0]).len());
    }
    s
}

/// Point d'abscisse `s`, ramené aux extrémités de la ligne.
pub fn point_a(l: &[V2], cumul: &[f64], s: f64) -> V2 {
    let s = s.clamp(0.0, cumul[cumul.len() - 1]);
    let i = cumul.partition_point(|&c| c < s).clamp(1, l.len() - 1);
    l[i - 1] + (l[i] - l[i - 1]) * ((s - cumul[i - 1]) / (cumul[i] - cumul[i - 1]).max(1e-12))
}

/// Altitudes de l'IGN sur une grille sans trou, prolongée à ses bords.
pub struct Terrain {
    o: V2,
    pas: V2,
    nx: usize,
    ny: usize,
    z: Vec<f64>,
}

impl Terrain {
    /// Absent si la grille est vide ou connue sur moins de la moitié de ses nœuds.
    pub fn new(r: &Relief) -> Option<Terrain> {
        let (nx, ny) = (r.nx, r.ny());
        if nx < 2 || ny < 2 {
            return None;
        }
        let mut z: Vec<Option<f64>> = (0..ny).flat_map(|j| (0..nx).map(move |i| r.noeud(i, j))).collect();
        if 2 * z.iter().flatten().count() < nx * ny {
            return None;
        }
        // Un nœud sans donnée prend la moyenne de ses voisins connus, de proche en proche.
        while z.iter().any(Option::is_none) {
            z = (0..nx * ny)
                .map(|k| {
                    z[k].or_else(|| {
                        let (i, j) = (k % nx, k / nx);
                        let mut v = Vec::new();
                        v.extend((i > 0).then(|| z[k - 1]).flatten());
                        v.extend((i + 1 < nx).then(|| z[k + 1]).flatten());
                        v.extend((j > 0).then(|| z[k - nx]).flatten());
                        v.extend((j + 1 < ny).then(|| z[k + nx]).flatten());
                        (!v.is_empty()).then(|| v.iter().sum::<f64>() / v.len() as f64)
                    })
                })
                .collect();
        }
        Some(Terrain { o: v2(r.o[0], r.o[1]), pas: v2(r.pas[0], r.pas[1]), nx, ny, z: z.into_iter().flatten().collect() })
    }

    /// Altitude du terrain naturel (m NGF).
    pub fn z(&self, p: V2) -> f64 {
        let u = ((p.x - self.o.x) / self.pas.x).clamp(0.0, (self.nx - 1) as f64);
        let v = ((p.y - self.o.y) / self.pas.y).clamp(0.0, (self.ny - 1) as f64);
        let (i, j) = ((u as usize).min(self.nx - 2), (v as usize).min(self.ny - 2));
        let (s, t, k) = (u - i as f64, v - j as f64, j * self.nx + i);
        let sud = self.z[k] * (1.0 - s) + self.z[k + 1] * s;
        let nord = self.z[k + self.nx] * (1.0 - s) + self.z[k + self.nx + 1] * s;
        sud * (1.0 - t) + nord * t
    }
}

/// Route d'accès.
pub struct Route {
    pub axe: Vec<V2>,
    /// Segments de l'axe : départ, direction, longueur.
    pub segments: Vec<(V2, V2, f64)>,
    /// Largeur de la chaussée existante (m).
    pub largeur: f64,
    /// La parcelle est à gauche de l'axe (1) ou à sa droite (−1).
    pub cote: f64,
    /// Points de l'axe tous les mètres, avec l'altitude de la route.
    pub releve: Vec<(V2, f64)>,
    /// Bord de la chaussée du côté de la parcelle, de même.
    pub bord: Vec<(V2, f64)>,
}

pub struct Lieu {
    pub terrain: Terrain,
    pub route: Route,
    /// Distance de la file du parc à l'axe de la route, élargie devant lui (m).
    pub ecart: f64,
    pub parcelle: Region,
    /// Accès retenu, sur la limite de la parcelle.
    pub acces: V2,
    /// Côtés de la parcelle qui ne bordent pas la route.
    pub limites: Vec<[V2; 2]>,
    voisins: Vec<Voisin>,
    /// Obstacles, dont les `proches` premiers sont sur la parcelle ou contre elle.
    obstacles: Vec<Zone>,
    proches: usize,
    /// Domaine public utilisable le long de la route : distance à l'axe (m).
    bande: f64,
    /// Ce qu'une rampe rencontre autour de la parcelle, retenu au fil des essais.
    masque: Masque,
    /// Pente maximale de la rampe, et largeur de son trottoir (m).
    pub rampe_max: f64,
    pub trottoir: f64,
    /// Implantations essayées.
    pub essais: Cell<u32>,
}

/// Ce qu'une rampe rencontre en un point.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Passage {
    /// Voisin, bâtiment, ou terrain hors du projet.
    Bloque,
    /// Chaussée existante : la rampe n'y est que sur ses premiers mètres.
    Route,
    Libre,
}

/// Carte des passages, au pas de 25 cm, remplie à la demande.
struct Masque {
    o: V2,
    nx: usize,
    cases: Vec<Cell<Option<Passage>>>,
}

impl Masque {
    const PAS: f64 = 0.25;
    const MARGE: f64 = 40.0;

    fn new(p: &[V2]) -> Masque {
        let borne = |f: fn(&V2) -> f64| p.iter().map(f).fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), v| (a.min(v), b.max(v)));
        let ((x0, x1), (y0, y1)) = (borne(|q| q.x), borne(|q| q.y));
        let n = |a: f64, b: f64| ((b - a + 2.0 * Self::MARGE) / Self::PAS).ceil() as usize + 1;
        let (nx, ny) = (n(x0, x1), n(y0, y1));
        Masque { o: v2(x0 - Self::MARGE, y0 - Self::MARGE), nx, cases: vec![Cell::new(None); nx * ny] }
    }
}

struct Voisin {
    nom: String,
    zone: Zone,
    /// Bande étroite entre l'étude et la route : le parc la traverse, faute de quoi il n'a pas d'accès.
    bande: bool,
}

/// Une route borde un côté de la parcelle si son axe passe à moins de cette distance (m).
const BORD_MAX: f64 = 12.0;

/// Un côté de la parcelle aussi près de l'axe est posé sur la chaussée (m).
const SUR_CHAUSSEE: f64 = 2.0;

/// Vide laissé autour d'un bâtiment ou d'un autre obstacle (m).
const MARGE_BATI: f64 = 0.5;

/// Au-delà, le domaine public entre la route et la parcelle reste libre (m).
const BANDE_MAX: f64 = 3.0;

fn region(contour: &[[f64; 2]]) -> Region {
    let mut r: Vec<V2> = clean_ring(&contour.iter().map(|q| v2(q[0], q[1])).collect::<Vec<_>>());
    if signed_area(&r) < 0.0 {
        r.reverse();
    }
    Region::new(vec![r])
}

/// Contour fermé et son rectangle englobant, pour écarter vite les points éloignés.
struct Zone {
    min: V2,
    max: V2,
    r: Region,
}

impl Zone {
    fn new(r: Region) -> Zone {
        let (mut min, mut max) = (v2(f64::INFINITY, f64::INFINITY), v2(f64::NEG_INFINITY, f64::NEG_INFINITY));
        for q in r.rings.iter().flatten() {
            min = v2(min.x.min(q.x), min.y.min(q.y));
            max = v2(max.x.max(q.x), max.y.max(q.y));
        }
        Zone { min, max, r }
    }
    fn contient(&self, q: V2) -> bool {
        self.a_moins_de(q, 0.0)
    }
    /// Les rectangles englobants sont-ils à moins de `m` mètres l'un de l'autre ?
    fn touche(&self, z: &Zone, m: f64) -> bool {
        self.min.x < z.max.x + m && z.min.x < self.max.x + m && self.min.y < z.max.y + m && z.min.y < self.max.y + m
    }
    /// Le point est-il dans la zone, ou à moins de `m` mètres d'elle ?
    fn a_moins_de(&self, q: V2, m: f64) -> bool {
        q.x > self.min.x - m && q.x < self.max.x + m && q.y > self.min.y - m && q.y < self.max.y + m && (self.r.contains(q) || (m > 0.0 && au_bord(&self.r, q) < m))
    }
}

/// Distance d'un point au contour d'une région.
fn au_bord(r: &Region, p: V2) -> f64 {
    r.rings.iter().map(|c| plus_pres(p, &[&c[..], &c[..1]].concat()).0).fold(f64::INFINITY, f64::min)
}

/// Axe de la route qui passe devant l'accès : le tronçon le plus proche, prolongé de part et d'autre
/// par ceux qui le suivent sans virage brusque.
fn assembler(troncons: &[TronconIn], acces: V2) -> Option<(Vec<V2>, f64)> {
    const RACCORD: f64 = 1.0;
    let mut reste: Vec<(Vec<V2>, f64)> = troncons
        .iter()
        .map(|t| (ligne(&t.axe), t.largeur))
        .filter(|(a, _)| a.len() > 1)
        .collect();
    let (k, d) = reste.iter().map(|(a, _)| plus_pres(acces, a).0).enumerate().min_by(|a, b| a.1.total_cmp(&b.1))?;
    if d > 25.0 {
        return None;
    }
    let (mut axe, largeur) = reste.swap_remove(k);
    for _ in 0..2 {
        // Prolonge le bout de la ligne, puis la retourne pour prolonger l'autre bout.
        loop {
            let (fin, sens) = (axe[axe.len() - 1], (axe[axe.len() - 1] - axe[axe.len() - 2]).norm());
            let suite = (0..reste.len())
                .flat_map(|i| [(i, false), (i, true)])
                .filter_map(|(i, inverse)| {
                    let a = &reste[i].0;
                    let n = a.len();
                    let (p, q) = if inverse { (a[n - 1], a[n - 2]) } else { (a[0], a[1]) };
                    ((p - fin).len() < RACCORD).then(|| (i, inverse, (q - p).norm().dot(sens)))
                })
                .max_by(|a, b| a.2.total_cmp(&b.2));
            match suite {
                Some((i, inverse, cos)) if cos > 0.5 => {
                    let mut a = reste.swap_remove(i).0;
                    if inverse {
                        a.reverse();
                    }
                    axe.extend(a.into_iter().skip(1));
                }
                _ => break,
            }
        }
        axe.reverse();
    }
    Some((axe, largeur))
}

/// Partie de l'axe qui passe devant la parcelle, 60 m de plus à chaque bout.
fn abords(axe: &[V2], parcelle: &[V2]) -> Vec<V2> {
    let cumul = abscisses(axe);
    let s = parcelle.iter().map(|&q| {
        let (_, r, i) = plus_pres(q, axe);
        cumul[i] + (r - axe[i]).len()
    });
    let (a, b) = s.fold((f64::INFINITY, 0.0), |(a, b): (f64, f64), s| (a.min(s), b.max(s)));
    let (a, b) = ((a - 60.0).max(0.0), (b + 60.0).min(cumul[cumul.len() - 1]));
    let dedans = axe.iter().zip(&cumul).filter(|(_, &s)| s > a + 1e-6 && s < b - 1e-6).map(|(&q, _)| q);
    [point_a(axe, &cumul, a)].into_iter().chain(dedans).chain([point_a(axe, &cumul, b)]).collect()
}

fn ligne(l: &[[f64; 2]]) -> Vec<V2> {
    let mut out: Vec<V2> = Vec::new();
    for q in l.iter().map(|q| v2(q[0], q[1])) {
        if out.last().is_none_or(|&p| (p - q).len() > 1e-6) {
            out.push(q);
        }
    }
    out
}

/// Distance du milieu d'un côté de la parcelle (sens direct) à une route, et point de l'axe en face,
/// si ce côté la borde : posé sur la chaussée, ou tourné vers elle.
fn donne_sur(a: V2, b: V2, axe: &[V2]) -> Option<(f64, V2)> {
    let m = (a + b) * 0.5;
    let (d, q, _) = plus_pres(m, axe);
    (d < SUR_CHAUSSEE || (q - m).norm().dot(-(b - a).norm().left()) > 0.5).then_some((d, q))
}

/// Côté de la parcelle que borde la plus haute des routes voisines, et son milieu : le plus long de
/// ceux qui sont à cette hauteur, à deux mètres près.
fn bordee(troncons: &[TronconIn], p: &[V2], terrain: &Terrain) -> Option<(usize, V2)> {
    let n = p.len();
    let lignes: Vec<Vec<V2>> = troncons.iter().map(|t| ligne(&t.axe)).filter(|a| a.len() > 1).collect();
    let cotes: Vec<(f64, f64, usize, V2)> = (0..n)
        .filter_map(|i| {
            let (a, b) = (p[i], p[(i + 1) % n]);
            let (d, q) = lignes.iter().filter_map(|l| donne_sur(a, b, l)).min_by(|a, b| a.0.total_cmp(&b.0))?;
            (d <= BORD_MAX).then(|| (terrain.z(q), (b - a).len(), i, (a + b) * 0.5))
        })
        .collect();
    let haut = cotes.iter().map(|c| c.0).fold(f64::NEG_INFINITY, f64::max);
    cotes.into_iter().filter(|c| c.0 > haut - 2.0).max_by(|a, b| a.1.total_cmp(&b.1)).map(|(_, _, i, m)| (i, m))
}

/// Sans tracé connu, la route longe la parcelle du côté de l'accès : ce côté et ceux qui le
/// prolongent sans angle marqué, décalés d'une demi-largeur vers l'extérieur.
fn longer(p: &[V2], cote: usize, largeur: f64) -> Vec<V2> {
    let n = p.len();
    let dir = |i: usize| (p[(i + 1) % n] - p[i % n]).norm();
    let suit = |a: usize, b: usize| dir(a).dot(dir(b)) > 35f64.to_radians().cos();
    let (mut i0, mut nb) = (cote, 1);
    while nb < n - 1 && suit(i0 + n - 1, i0) {
        i0 = (i0 + n - 1) % n;
        nb += 1;
    }
    while nb < n - 1 && suit(i0 + nb - 1, i0 + nb) {
        nb += 1;
    }
    let ligne: Vec<V2> = (0..=nb).map(|k| p[(i0 + k) % n]).collect();
    // Parcelle dans le sens direct : l'extérieur est à droite.
    let dehors = |i: usize| -dir(i).left();
    let mut axe: Vec<V2> = ligne
        .iter()
        .enumerate()
        .map(|(k, &q)| {
            let (a, b) = (dehors(i0 + k.saturating_sub(1)), dehors(i0 + k.min(nb - 1)));
            let m = (a + b).norm();
            q + m * (largeur / 2.0 / m.dot(a).max(0.5))
        })
        .collect();
    let bout = 30.0;
    axe.insert(0, axe[0] - dir(i0) * bout);
    axe.push(axe[axe.len() - 1] + dir(i0 + nb - 1) * bout);
    axe
}

/// Voisin, qui n'est qu'une bande s'il tient tout entier à moins de `couloir` mètres de l'axe de la
/// route et touche un côté de l'étude qui la borde.
fn voisin(v: &VoisinIn, axe: &[V2], bordants: &[[V2; 2]], couloir: f64) -> Voisin {
    let zone = Zone::new(region(&v.contour));
    let longe = zone.r.rings[0].iter().all(|&q| plus_pres(q, axe).0 < couloir);
    let touche = || {
        bordants.iter().any(|[a, b]| {
            let (long, dehors) = ((*b - *a).len(), -(*b - *a).norm().left());
            (0..=long as usize).any(|i| zone.contient(*a + (*b - *a) * ((i as f64 + 0.5) / (long.floor() + 1.0)) + dehors * 0.3))
        })
    };
    Voisin { nom: v.nom.clone(), bande: longe && touche(), zone }
}

impl Lieu {
    pub fn new(site: &Site, o: &Pente) -> Result<Lieu, String> {
        let mut p = clean_ring(&site.parcel.iter().map(|q| v2(q[0], q[1])).collect::<Vec<_>>());
        if p.len() < 3 || signed_area(&p).abs() < 10.0 {
            return Err("Parcelle invalide".into());
        }
        // Accès, avant de remettre la parcelle dans le sens direct.
        let n = p.len();
        let e = site.entries.iter().find(|e| e.edge < n).map(|e| (e.edge, e.t));
        let (cote, t) = e.unwrap_or_else(|| ((0..n).max_by(|&a, &b| (p[(a + 1) % n] - p[a]).len().total_cmp(&(p[(b + 1) % n] - p[b]).len())).unwrap(), 0.5));
        let acces = p[cote] + (p[(cote + 1) % n] - p[cote]) * t.clamp(0.0, 1.0);
        let cote = if signed_area(&p) < 0.0 {
            p.reverse();
            (2 * n - 2 - cote) % n
        } else {
            cote
        };
        // Position donnée : la route est celle qu'elle longe.
        let (cote, acces) = o.file.map_or((cote, acces), |f| {
            let m = (v2(f.p[0][0], f.p[0][1]) + v2(f.p[1][0], f.p[1][1])) * 0.5;
            let (_, q, i) = plus_pres(m, &[&p[..], &p[..1]].concat());
            (i, q)
        });
        let terrain = site
            .relief
            .as_ref()
            .and_then(Terrain::new)
            .ok_or("Relief inconnu : importez le terrain depuis la carte IGN pour étudier un parc en pente")?;

        // Un accès loin de toute route est reposé sur celle qui borde la parcelle par le haut.
        let desservi = o.routes.iter().any(|r| plus_pres(acces, &ligne(&r.axe)).0 <= BORD_MAX);
        let (cote, acces) = if desservi { None } else { bordee(&o.routes, &p, &terrain) }.unwrap_or((cote, acces));

        let voulue = o.largeur_route.max(3.0);
        let (axe, largeur) = assembler(&o.routes, acces).unwrap_or_else(|| (longer(&p, cote, voulue), voulue));
        let (axe, largeur) = (abords(&axe, &p), largeur.max(2.5));

        // Côtés qui bordent la route, sauf ceux qui sont nettement plus loin que le plus proche.
        let face: Vec<Option<f64>> = (0..n).map(|i| donne_sur(p[i], p[(i + 1) % n], &axe).map(|x| x.0)).collect();
        let devant = face.iter().flatten().copied().fold(f64::INFINITY, f64::min);
        let (bordants, limites): (Vec<_>, Vec<_>) = (0..n).partition(|&i| face[i].is_some_and(|d| d < devant + 4.0));
        let cote = |i: usize| [p[i], p[(i + 1) % n]];
        let (bordants, limites): (Vec<_>, Vec<_>) = (bordants.into_iter().map(cote).collect(), limites.into_iter().map(cote).collect());
        let pres = p.iter().map(|&q| plus_pres(q, &axe).0).chain([devant]).fold(f64::INFINITY, f64::min);
        let ecart = (voulue.max(largeur) - largeur / 2.0).max(pres - BANDE_MAX);

        // Un côté de la parcelle a l'intérieur à sa gauche.
        let sens: f64 = bordants
            .iter()
            .map(|[a, b]: &[V2; 2]| {
                let i = plus_pres((*a + *b) * 0.5, &axe).2;
                (*b - *a).dot((axe[i + 1] - axe[i]).norm())
            })
            .sum();
        let bande = ecart.max(if devant.is_finite() { devant } else { 0.0 }) + 0.5;
        let voisins = o.voisins.iter().filter(|v| v.contour.len() > 2).map(|v| voisin(v, &axe, &bordants, bande + 1.0)).collect();

        let emprise = Zone::new(Region::new(vec![p.clone()]));
        let (mut obstacles, loin): (Vec<Zone>, Vec<Zone>) = [&site.exclusions, &site.landscapes, &site.basins, &o.batis]
            .into_iter()
            .flatten()
            .chain(site.buildings.iter().map(|b| &b.poly))
            .filter(|v| v.len() > 2)
            .map(|v| Zone::new(region(v)))
            .partition(|z| z.touche(&emprise, bande + 1.0));
        let proches = obstacles.len();
        obstacles.extend(loin);

        let cumul = abscisses(&axe);
        let total = cumul[cumul.len() - 1];
        let segments: Vec<(V2, V2, f64)> = axe.windows(2).map(|w| (w[0], (w[1] - w[0]).norm(), (w[1] - w[0]).len())).collect();
        let cote = if sens < 0.0 { -1.0 } else { 1.0 };
        let relever = |ecart: f64| -> Vec<(V2, f64)> {
            (0..=total.ceil() as usize)
                .map(|k| {
                    let q = point_a(&axe, &cumul, k as f64);
                    let q = q + segments[plus_pres(q, &axe).2].1.left() * ecart;
                    (q, terrain.z(q))
                })
                .collect()
        };
        let (releve, bord) = (relever(0.0), relever(cote * largeur / 2.0));
        Ok(Lieu {
            terrain,
            route: Route { axe, segments, largeur, cote, releve, bord },
            ecart,
            masque: Masque::new(&p),
            rampe_max: o.rampe_max.clamp(0.05, nf::PENTE_RAMPE_MAX.v),
            trottoir: o.trottoir.clamp(esquisse::TROTTOIR, 2.0),
            essais: Cell::new(0),
            parcelle: Region::new(vec![p]),
            acces,
            limites,
            voisins,
            obstacles,
            proches,
            bande,
        })
    }

    /// Un obstacle a-t-il un sommet, ou un milieu de côté, dans la forme décrite par `dedans` ?
    pub fn obstacle_dans(&self, dedans: impl Fn(V2) -> bool) -> bool {
        self.obstacles[..self.proches].iter().any(|z| {
            let c = &z.r.rings[0];
            (0..c.len()).any(|i| dedans(c[i]) || dedans((c[i] + c[(i + 1) % c.len()]) * 0.5))
        })
    }

    fn chez_un_voisin(&self, q: V2) -> bool {
        self.voisins.iter().any(|v| !v.bande && v.zone.contient(q))
    }

    /// Ce que ces formes occupent chez les voisins, hors de l'étude : nom de la parcelle, surface
    /// occupée et surface totale (m²).
    pub fn emprises(&self, formes: Vec<Region>) -> Vec<(String, f64, f64)> {
        const PAS: f64 = 0.5;
        let mut prises = vec![0.0; self.voisins.len()];
        for f in formes.into_iter().map(Zone::new) {
            let n = |a: f64, b: f64| ((b - a) / PAS).ceil() as usize;
            for (i, j) in (0..n(f.min.x, f.max.x)).flat_map(|i| (0..n(f.min.y, f.max.y)).map(move |j| (i, j))) {
                let q = f.min + v2(i as f64 + 0.5, j as f64 + 0.5) * PAS;
                if f.contient(q) && !self.parcelle.contains(q) {
                    if let Some(k) = self.voisins.iter().position(|v| v.zone.contient(q)) {
                        prises[k] += PAS * PAS;
                    }
                }
            }
        }
        self.voisins.iter().zip(prises).filter(|(_, m2)| *m2 > 1.0).map(|(v, m2)| (v.nom.clone(), m2, v.zone.r.area())).collect()
    }

    /// Distance d'un point du parc aux limites voisines (m) ; négative s'il sort du terrain, fait de
    /// la parcelle et du domaine public qui la sépare de la route.
    pub fn recul(&self, q: V2) -> f64 {
        let bande = || plus_pres(q, &self.route.axe).0 <= self.bande && !self.chez_un_voisin(q);
        let occupe = self.obstacles[..self.proches].iter().any(|z| z.a_moins_de(q, MARGE_BATI));
        if occupe || !(self.parcelle.contains(q) || bande()) {
            return -au_bord(&self.parcelle, q);
        }
        self.limites.iter().map(|l| plus_pres(q, l).0).fold(f64::INFINITY, f64::min)
    }

    /// Une rampe peut-elle passer ici ? Parcelle, route, et domaine public qui les borde.
    pub fn passage(&self, q: V2) -> Passage {
        let (m, pas) = (&self.masque, Masque::PAS);
        let (i, j) = (((q.x - m.o.x) / pas + 0.5) as usize, ((q.y - m.o.y) / pas + 0.5) as usize);
        // Le bord de la carte est à 40 m de la parcelle : personne n'y passe.
        let Some(case) = m.cases.get(j * m.nx + i).filter(|_| i > 0 && j > 0 && i < m.nx) else {
            return Passage::Bloque;
        };
        case.get().unwrap_or_else(|| {
            let v = self.releve_passage(m.o + v2(i as f64, j as f64) * pas);
            case.set(Some(v));
            v
        })
    }

    fn releve_passage(&self, q: V2) -> Passage {
        let d = plus_pres(q, &self.route.axe).0;
        let permis = || self.parcelle.contains(q) || if self.voisins.is_empty() { d <= self.bande } else { !self.chez_un_voisin(q) };
        if self.obstacles.iter().any(|z| z.a_moins_de(q, MARGE_BATI)) || !permis() {
            Passage::Bloque
        } else if d < self.route.largeur / 2.0 + 0.2 {
            Passage::Route
        } else {
            Passage::Libre
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(axe: &[[f64; 2]], largeur: f64) -> TronconIn {
        TronconIn { axe: axe.to_vec(), largeur }
    }

    /// Les tronçons qui se suivent forment un seul axe, dans l'ordre ; la voie qui tourne à angle
    /// droit et le chemin éloigné restent dehors.
    #[test]
    fn l_axe_suit_la_route() {
        let troncons = [
            t(&[[50.0, 0.0], [80.0, 5.0]], 3.5),
            t(&[[50.0, 0.0], [0.0, 0.0]], 4.0),
            t(&[[80.0, 5.0], [82.0, -40.0]], 5.0),
            t(&[[110.0, 12.0], [80.0, 5.0]], 3.5),
            t(&[[0.0, -30.0], [100.0, -30.0]], 3.0),
        ];
        let (axe, largeur) = assembler(&troncons, v2(20.0, -3.0)).unwrap();
        assert_eq!(largeur, 4.0);
        let (a, b) = (axe[0], axe[axe.len() - 1]);
        let (a, b) = if a.x < b.x { (a, b) } else { (b, a) };
        assert_eq!((a.x, b.x, axe.len()), (0.0, 110.0, 4));
        assert!(assembler(&troncons, v2(20.0, 80.0)).is_none(), "route trop loin de l'accès");
    }

    /// Sans tracé, l'axe est décalé d'une demi-largeur au-delà du côté de l'accès.
    #[test]
    fn sans_trace_la_route_longe_la_parcelle() {
        let p = [v2(0.0, 0.0), v2(60.0, 0.0), v2(60.0, 40.0), v2(30.0, 42.0), v2(0.0, 40.0)];
        let axe = longer(&p, 2, 6.0);
        let devant = &axe[1..axe.len() - 1];
        assert!(devant.iter().all(|q| q.y > 42.9 && q.y < 45.4), "{axe:?}");
        assert!(axe[0].x > 85.0 && axe[axe.len() - 1].x < -25.0, "prolongée de part et d'autre");
    }
}
