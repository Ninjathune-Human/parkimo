//! Plate-forme : le sol horizontal où l'ouvrage est posé, sur toute la parcelle. Sa cote, la terre à
//! déplacer pour l'obtenir, celle à retenir en limite, et l'écart avec la voie devant chaque entrée.

use super::r3;
use crate::circulation::dist_to_poly;
use crate::geom::{signed_area, v2, Quad, V2};
use crate::model::{Site, P2};
use crate::normes::nf;
use crate::relief::Relief;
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

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct PlateformeOut {
    /// Altitude (m NGF).
    pub cote: f64,
    /// Terre en place, sans foisonnement ni la fouille d'un parc enterré (m³).
    pub deblai: f64,
    pub remblai: f64,
    /// Terre à retenir en limite de parcelle, au plus haut : au-dessus, puis au-dessous de la plate-forme (m).
    pub amont: f64,
    pub aval: f64,
    pub entrees: Vec<EntreeOut>,
    /// Point dégagé où inscrire la cote.
    pub repere: P2,
}

#[derive(Serialize, Clone, Copy, Debug, PartialEq)]
pub struct EntreeOut {
    /// Altitude de la voie (m NGF), et hauteur de la plate-forme au-dessus d'elle (m).
    pub voie: f64,
    pub ecart: f64,
    /// Écart que l'accès peut rattraper avant l'ouvrage : 5 % sur les 4 premiers mètres, puis 18 %.
    pub rattrapable: f64,
}

impl EntreeOut {
    pub fn depassement(&self) -> f64 {
        self.ecart.abs() - self.rattrapable
    }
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

/// Plate-forme de la parcelle, si le relief est connu.
pub fn calculer(site: &Site, calage: Calage, cote: f64, dalle: &[P2; 4]) -> Option<PlateformeOut> {
    let r = site.relief.as_ref()?;
    let pt = |p: &P2| v2(p[0], p[1]);
    let parcelle: Vec<V2> = site.parcel.iter().map(pt).collect();
    let dalle: Vec<V2> = dalle.iter().map(pt).collect();
    let noeuds = r.dans(&site.parcel);
    if noeuds.is_empty() {
        return None;
    }
    let (n, surface) = (parcelle.len(), signed_area(&parcelle));
    let dans_dalle = |p: V2| Quad([dalle[0], dalle[1], dalle[2], dalle[3]]).contains(p);

    let acces: Vec<(f64, f64)> = site
        .entries
        .iter()
        .filter(|e| e.edge < n)
        .filter_map(|e| {
            let (a, b) = (parcelle[e.edge], parcelle[(e.edge + 1) % n]);
            let p = a + (b - a) * e.t;
            let l = if dans_dalle(p) { 0.0 } else { au_bord(p, &dalle) };
            let palier = nf::LONGUEUR_DEBOUCHE.v;
            let rattrapable = nf::PENTE_DEBOUCHE_MAX.v * l.min(palier) + nf::PENTE_RAMPE_MAX.v * (l - palier).max(0.0);
            Some((voie(r, p, (b - a).norm().left() * -surface.signum())?, rattrapable))
        })
        .collect();

    let moyenne = noeuds.iter().map(|x| x.1).sum::<f64>() / noeuds.len() as f64;
    let cote = match calage {
        Calage::Imposee => cote,
        Calage::Entree => acces.first().map_or(moyenne, |a| a.0),
        Calage::Equilibree => moyenne,
    };
    let cote = (cote * 100.0).round() / 100.0;
    let volume = |f: &dyn Fn(f64) -> f64| (surface.abs() * noeuds.iter().map(|x| f(x.1).max(0.0)).sum::<f64>() / noeuds.len() as f64).round();
    let limite: Vec<f64> = (0..n)
        .flat_map(|i| {
            let (a, d) = (parcelle[i], parcelle[(i + 1) % n] - parcelle[i]);
            let k = d.len().ceil().max(1.0) as usize;
            (0..k).map(move |j| a + d * (j as f64 / k as f64))
        })
        .filter_map(|p| r.altitude(xy(p)))
        .collect();
    // La cote s'inscrit à l'écart de la limite, de la dalle et des bâtiments.
    let batiments: Vec<Vec<V2>> = site.buildings.iter().map(|b| b.poly.iter().map(pt).collect()).collect();
    let degagement = |p: V2| batiments.iter().chain([&parcelle, &dalle]).map(|c| au_bord(p, c)).fold(f64::MAX, f64::min);
    let repere = noeuds.iter().filter(|x| !dans_dalle(pt(&x.0))).max_by(|a, b| degagement(pt(&a.0)).total_cmp(&degagement(pt(&b.0))));

    Some(PlateformeOut {
        cote,
        deblai: volume(&|z| z - cote),
        remblai: volume(&|z| cote - z),
        amont: r3(limite.iter().map(|z| z - cote).fold(0.0, f64::max)),
        aval: r3(limite.iter().map(|z| cote - z).fold(0.0, f64::max)),
        entrees: acces.into_iter().map(|(voie, rattrapable)| EntreeOut { voie: r3(voie), ecart: r3(cote - voie), rattrapable: r3(rattrapable) }).collect(),
        repere: repere.map_or_else(|| xy((dalle[0] + dalle[2]) * 0.5), |x| x.0.map(r3)),
    })
}
