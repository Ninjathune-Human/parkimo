//! Plate-forme : le sol nivelé du projet, sur toute la parcelle. Horizontal sous un ouvrage, en pente
//! douce sous un parc de surface. Sa cote, la terre à déplacer pour l'obtenir, celle à retenir en
//! limite, et l'écart avec la voie devant chaque entrée.

use crate::circulation::dist_to_poly;
use crate::geom::{signed_area, v2, Quad, V2};
use crate::model::{Layout, Site, P2};
use crate::normes::{accessibilite, nf};
use crate::relief::{gradient, Relief};
use serde::{Deserialize, Serialize};

/// Ce qui fixe la cote, quand le relief est connu.
#[derive(Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Calage {
    /// Autant de déblai que de remblai.
    #[default]
    Equilibree,
    /// Au niveau de la voie devant la première entrée.
    Entree,
    Imposee,
}

/// Direction de la pente ; elle descend toujours avec le terrain.
#[derive(Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Sens {
    #[default]
    Terrain,
    /// Le long des rangées, ou en travers.
    Rangees,
    Travers,
}

#[derive(Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[serde(default)]
pub struct Plateforme {
    pub calage: Calage,
    /// Altitude au repère (m NGF), si elle est imposée.
    pub cote: f64,
    /// Pente d'un parc de surface (m/m) ; absente : celle du terrain, 2 % au plus pour que les places
    /// adaptées restent admises partout.
    pub pente: Option<f64>,
    pub sens: Sens,
}

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct PlateformeOut {
    /// Altitude au repère, puis la plus basse et la plus haute (m NGF).
    pub cote: f64,
    pub bas: f64,
    pub haut: f64,
    /// Pente (m/m), et ce dont on monte par mètre en x et en y.
    pub pente: f64,
    pub montee: P2,
    pub repere: P2,
    /// Terre en place, sans foisonnement ni la fouille d'un parc enterré (m³).
    pub deblai: f64,
    pub remblai: f64,
    /// Terre à retenir en limite de parcelle, au plus haut : au-dessus, puis au-dessous de la plate-forme (m).
    pub amont: f64,
    pub aval: f64,
    pub entrees: Vec<EntreeOut>,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
pub struct EntreeOut {
    /// Altitude de la voie (m NGF), et hauteur de la plate-forme au-dessus d'elle (m).
    pub voie: f64,
    pub ecart: f64,
    /// Écart que l'accès peut rattraper avant la dalle ou les places : 5 % sur 4 m, puis 18 %.
    pub rattrapable: f64,
}

impl EntreeOut {
    pub fn depassement(&self) -> f64 {
        self.ecart.abs() - self.rattrapable
    }
}

fn r3(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

fn pt(p: &P2) -> V2 {
    v2(p[0], p[1])
}

fn xy(p: V2) -> P2 {
    [p.x, p.y]
}

/// Distance d'un point au bord d'un contour fermé.
fn au_bord(p: V2, c: &[V2]) -> f64 {
    dist_to_poly(p, c).min(dist_to_poly(p, &[c[c.len() - 1], c[0]]))
}

/// Altitude de la voie devant une entrée : médiane entre 1 et 4 m hors de la parcelle.
fn voie(r: &Relief, p: V2, dehors: V2) -> Option<f64> {
    let mut z: Vec<f64> = (1..=4).filter_map(|k| r.altitude(xy(p + dehors * k as f64))).collect();
    z.sort_by(f64::total_cmp);
    z.get(z.len() / 2).copied().or_else(|| r.altitude(xy(p)))
}

/// Ce dont la plate-forme monte par mètre, en x et en y.
fn montee(g: &Plateforme, terrain: V2, angle: f64) -> V2 {
    let (s, c) = angle.to_radians().sin_cos();
    let axe = match g.sens {
        Sens::Terrain if terrain.len() > 1e-6 => terrain.norm(),
        Sens::Terrain | Sens::Rangees => v2(c, s),
        Sens::Travers => v2(-s, c),
    };
    let pente = g.pente.unwrap_or_else(|| terrain.len().min(accessibilite::PMR_DEVERS_MAX.v));
    axe * if axe.dot(terrain) < 0.0 { -pente } else { pente }
}

/// Plate-forme d'un parc de surface ou d'un ouvrage, si le relief est connu.
pub fn calculer(site: &Site, lay: &Layout) -> Option<PlateformeOut> {
    let r = site.relief.as_ref().filter(|_| lay.pente.is_none())?;
    let g = &site.plateforme;
    let parcelle: Vec<V2> = site.parcel.iter().map(pt).collect();
    let noeuds = r.dans(&site.parcel);
    if noeuds.is_empty() {
        return None;
    }
    let (n, surface, nb) = (parcelle.len(), signed_area(&parcelle), noeuds.len() as f64);
    let centre = noeuds.iter().fold(v2(0.0, 0.0), |c, x| c + pt(&x.0) * (1.0 / nb));
    let moyenne = noeuds.iter().map(|x| x.1).sum::<f64>() / nb;

    // Un ouvrage est posé à plat ; sa cote s'inscrit à l'écart de la dalle, de la limite et des bâtiments.
    // Celle d'un parc de surface vaut en son milieu.
    let dalle = lay.ouvrage.as_ref().map(|o| Quad(o.dalle.map(|p| pt(&p))));
    let (montee, repere) = match &dalle {
        Some(d) => {
            let batiments: Vec<Vec<V2>> = site.buildings.iter().map(|b| b.poly.iter().map(pt).collect()).collect();
            let degagement = |p: V2| batiments.iter().map(|b| &b[..]).chain([&parcelle[..], &d.0[..]]).map(|c| au_bord(p, c)).fold(f64::MAX, f64::min);
            let libre = noeuds.iter().map(|x| pt(&x.0)).filter(|p| !d.contains(*p)).max_by(|a, b| degagement(*a).total_cmp(&degagement(*b)));
            (v2(0.0, 0.0), libre.unwrap_or(d.center()))
        }
        None => {
            let terrain = gradient(&noeuds).map_or(v2(0.0, 0.0), |g| pt(&g));
            let milieu = noeuds.iter().map(|x| pt(&x.0)).min_by(|a, b| (*a - centre).len().total_cmp(&(*b - centre).len()));
            (montee(g, terrain, lay.angle), milieu.unwrap_or(centre))
        }
    };

    let acces: Vec<(V2, f64, f64)> = site
        .entries
        .iter()
        .filter(|e| e.edge < n)
        .filter_map(|e| {
            let (a, b) = (parcelle[e.edge], parcelle[(e.edge + 1) % n]);
            let p = a + (b - a) * e.t;
            let jusqua = |q: &Quad| if q.contains(p) { 0.0 } else { au_bord(p, &q.0) };
            let l = match &dalle {
                Some(d) => jusqua(d),
                None => lay.stalls.iter().map(|s| jusqua(&Quad(s.q.map(|p| pt(&p))))).fold(f64::MAX, f64::min),
            };
            let palier = nf::LONGUEUR_DEBOUCHE.v;
            let rattrapable = nf::PENTE_DEBOUCHE_MAX.v * l.min(palier) + nf::PENTE_RAMPE_MAX.v * (l - palier).clamp(0.0, 1000.0);
            Some((p, voie(r, p, (b - a).norm().left() * -surface.signum())?, rattrapable))
        })
        .collect();

    let equilibree = moyenne + montee.dot(repere - centre);
    let cote = match g.calage {
        Calage::Imposee => g.cote,
        Calage::Entree => acces.first().map_or(equilibree, |(p, z, _)| z - montee.dot(*p - repere)),
        Calage::Equilibree => equilibree,
    };
    let cote = (cote * 100.0).round() / 100.0;
    let sol = |p: V2| cote + montee.dot(p - repere);

    // Terre au-dessus du sol fini, puis au-dessous.
    let ecarts: Vec<f64> = noeuds.iter().map(|x| x.1 - sol(pt(&x.0))).collect();
    let volume = |signe: f64| (surface.abs() * ecarts.iter().map(|e| (signe * e).max(0.0)).sum::<f64>() / nb).round();
    let limite: Vec<f64> = (0..n)
        .flat_map(|i| {
            let (a, d) = (parcelle[i], parcelle[(i + 1) % n] - parcelle[i]);
            let k = d.len().ceil().max(1.0) as usize;
            (0..k).map(move |j| a + d * (j as f64 / k as f64))
        })
        .filter_map(|p| Some(r.altitude(xy(p))? - sol(p)))
        .collect();
    let altitudes = || parcelle.iter().map(|p| sol(*p));

    Some(PlateformeOut {
        cote,
        bas: r3(altitudes().fold(f64::MAX, f64::min)),
        haut: r3(altitudes().fold(f64::MIN, f64::max)),
        pente: (montee.len() * 1e4).round() / 1e4,
        montee: xy(montee),
        repere: xy(repere).map(r3),
        deblai: volume(1.0),
        remblai: volume(-1.0),
        amont: r3(limite.iter().copied().fold(0.0, f64::max)),
        aval: r3(limite.iter().map(|e| -e).fold(0.0, f64::max)),
        entrees: acces.into_iter().map(|(p, voie, rattrapable)| EntreeOut { voie: r3(voie), ecart: r3(sol(p) - voie), rattrapable: r3(rattrapable) }).collect(),
    })
}
