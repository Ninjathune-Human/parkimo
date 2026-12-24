//! Coupe du parc au droit d'un portique, prête à dessiner : l'écran et l'export AutoCAD montrent la
//! même. Distances comptées depuis la rive côté route, négatives vers elle ; altitudes NGF (m).

use super::parc::{esquisse::*, Parc};
use super::{p2, r2, Pente};
use crate::model::P2;
use serde::Serialize;

/// Nature d'un trait de la coupe.
#[derive(Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Nature {
    Terre,
    Remblai,
    Naturel,
    Route,
    Dalle,
    Poutre,
    Beton,
    Pieu,
    Garde,
    Voiture,
    Cote,
    Limite,
}

/// Ligne ou contour fermé (`f`) : points (distance, altitude).
#[derive(Serialize, Clone, Debug)]
pub struct TraitOut {
    pub c: Nature,
    pub p: Vec<P2>,
    pub f: bool,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct TexteOut {
    pub t: String,
    pub p: P2,
    /// Se termine en `p` (−1), est centré dessus (0) ou en part (1).
    pub a: i8,
    /// Écrit de bas en haut.
    pub v: bool,
    /// Place disponible ; 0 si rien ne la limite (m).
    pub l: f64,
    /// "fort", "sol" (sur la terre), "exces" (au-delà de la hauteur admise), ou rien.
    pub c: &'static str,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct CoupeOut {
    /// Extrémités de la coupe sur le plan.
    pub trait_: [P2; 2],
    /// Cadre du dessin : distance et altitude minimales, puis maximales.
    pub cadre: [f64; 4],
    pub dessin: Vec<TraitOut>,
    pub textes: Vec<TexteOut>,
    /// Hauteur de la façade.
    pub facade: f64,
    /// Mur sous la route : pied et tête.
    pub mur: P2,
    /// Plateaux, du haut vers le bas : largeur, altitude côté route et côté aval, hauteur des poutres.
    pub plateaux: Vec<[f64; 4]>,
    /// Poteaux : distance, pied, tête.
    pub poteaux: Vec<[f64; 3]>,
    /// Limite de la parcelle en aval : distance.
    pub limite: Option<f64>,
    /// Relevé du terrain, naturel puis fini sous le parc : distance, altitude.
    #[serde(skip)]
    pub naturel: Vec<P2>,
    #[serde(skip)]
    pub fini: Vec<P2>,
}

fn m2(x: f64) -> String {
    format!("{x:.2}").replace('.', ",")
}

fn m1(x: f64) -> String {
    format!("{x:.1}").replace('.', ",")
}

impl CoupeOut {
    fn ligne(&mut self, c: Nature, p: &[P2]) {
        self.dessin.push(TraitOut { c, p: p.iter().map(|q| q.map(r2)).collect(), f: false });
    }
    fn forme(&mut self, c: Nature, p: &[P2]) {
        self.ligne(c, p);
        self.dessin.last_mut().unwrap().f = true;
    }
    fn texte(&mut self, t: String, p: P2, a: i8, c: &'static str) -> &mut TexteOut {
        self.textes.push(TexteOut { t, p: p.map(r2), a, c, ..Default::default() });
        self.textes.last_mut().unwrap()
    }
    /// Ligne de cote et ses deux traits obliques.
    fn cote(&mut self, a: P2, b: P2) {
        const K: f64 = 0.18;
        self.ligne(Nature::Cote, &[a, b]);
        for [d, z] in [a, b] {
            self.ligne(Nature::Cote, &[[d - K, z - K], [d + K, z + K]]);
        }
    }
    fn cote_horizontale(&mut self, d0: f64, d1: f64, z: f64, avant: &str) {
        if d1 - d0 >= 0.4 {
            self.cote([d0, z], [d1, z]);
            self.texte(format!("{avant}{}", m2(d1 - d0)), [(d0 + d1) / 2.0, z + 0.3], 0, "").l = r2(d1 - d0);
        }
    }
    fn voiture(&mut self, d: f64, sens: f64, sol: f64) {
        const PROFIL: [P2; 10] = [[0.0, 0.3], [0.05, 0.75], [0.35, 0.95], [0.85, 1.35], [1.3, 1.45], [2.35, 1.42], [3.1, 0.95], [4.2, 0.8], [4.4, 0.6], [4.4, 0.3]];
        self.forme(Nature::Voiture, &PROFIL.map(|[a, h]| [d + sens * a, sol + h]));
        for a in [0.85, 3.5] {
            let roue: Vec<P2> = (0..12)
                .map(|i| {
                    let (sin, cos) = (i as f64 * std::f64::consts::TAU / 12.0).sin_cos();
                    [d + sens * a + 0.31 * cos, sol + 0.3 + 0.31 * sin]
                })
                .collect();
            self.forme(Nature::Voiture, &roue);
        }
    }
}

pub fn coupe(x: &Parc, o: &Pente, s: f64) -> CoupeOut {
    const PAS: f64 = 0.25;
    let (c, large, chaussee) = (x.cadre, x.largeur(), x.lieu.route.largeur);
    let r = x.raccords.iter().min_by(|a, b| (a.s - s).abs().total_cmp(&(b.s - s).abs()));
    // Bord de la chaussée existante, puis élargie : distance et altitude.
    let (route, elargie) = r.map_or(([0.0; 2], [0.0; 2]), |r| ([-r.largeur, r.route.1], [((r.elargie.0 - r.route.0).len() - r.largeur).min(0.0), r.elargie.1]));
    let limite = (0..=60).map(|k| large + PAS * k as f64).find(|&d| !x.lieu.parcelle.contains(c.pos(s, d)) && x.lieu.recul(c.pos(s, d)) < 0.0);
    let naturel = |d: f64| x.naturel(s, d);
    let sol = |d: f64| if (-1e-9..=large + 1e-9).contains(&d) { x.sol(s, d) } else { naturel(d) };
    let (d0, d1) = (route[0] - chaussee - 1.5, (large + 2.5).max(limite.map_or(0.0, |l| l + 1.2)));
    let ds: Vec<f64> = (0..).map(|k| (d0 / PAS).ceil() * PAS + PAS * k as f64).take_while(|&d| d <= d1).collect();
    let (d0, d1) = (ds[0], ds[ds.len() - 1]);
    let plateaux: Vec<[f64; 4]> = x.plateaux.iter().enumerate().map(|(k, n)| [n.largeur, x.z(k, s, 0.0), x.z(k, s, n.largeur), n.poutre]).collect();
    let (haut, bas) = (plateaux[0], plateaux[plateaux.len() - 1]);
    let z0 = ds.iter().map(|&d| sol(d)).fold(f64::INFINITY, f64::min) - 2.4;
    let z1 = (haut[1] + 3.6).max(naturel(d0) + 0.5);
    let mur = x.mur(s);

    let mut v = CoupeOut {
        trait_: [p2(c.pos(s, d0)), p2(c.pos(s, d1))],
        cadre: [d0, z0, d1, z1].map(r2),
        mur: mur.map(r2),
        plateaux: plateaux.iter().map(|n| n.map(r2)).collect(),
        limite: limite.map(r2),
        naturel: ds.iter().map(|&d| [d, naturel(d)]).collect(),
        fini: ds.iter().filter(|&&d| (0.0..=large).contains(&d)).map(|&d| [d, sol(d)]).collect(),
        ..Default::default()
    };

    // Terre : sol fini, terrain naturel en tirets, terre remise sous la route élargie.
    let (avant, sous): (Vec<f64>, Vec<f64>) = ds.iter().partition(|&&d| d < 0.0);
    let profil = [[d0, z0]].into_iter().chain(avant.iter().map(|&d| [d, naturel(d)])).chain([[0.0, naturel(0.0)]]).chain(sous.iter().map(|&d| [d, sol(d)])).chain([[d1, z0]]);
    v.forme(Nature::Terre, &profil.collect::<Vec<_>>());
    let bord: Vec<P2> = ds.iter().filter(|&&d| d > route[0] && d < large).map(|&d| [d, naturel(d)]).collect();
    if route[0] < -0.2 {
        let dessous = bord.iter().rev().filter(|q| q[0] < 0.0).map(|&[d, z]| [d, z.min(route[1])]);
        v.forme(Nature::Remblai, &[route, [0.0, haut[1]], [0.0, naturel(0.0)]].into_iter().chain(dessous).collect::<Vec<_>>());
    }
    v.ligne(Nature::Naturel, &bord);

    // Route, élargie jusqu'à sa cote, puis trottoir jusqu'au parc.
    let (gauche, re) = (route[0] - chaussee, elargie[0]);
    v.forme(Nature::Route, &[[gauche, route[1] + 0.05], [route[0], route[1] + 0.05], [re, elargie[1] + 0.05], [re, elargie[1] - 0.25], [gauche, route[1] - 0.25]]);
    if re < -0.1 {
        v.forme(Nature::Dalle, &[[re, haut[1] + 0.1], [0.0, haut[1] + 0.1], [0.0, haut[1] - 0.12], [re, haut[1] - 0.12]]);
    }

    // Mur, poteaux et leurs appuis.
    let rect = |a: f64, b: f64, z0: f64, z1: f64| [[a, z0], [b, z0], [b, z1], [a, z1]];
    let [pied, tete] = mur;
    v.forme(Nature::Beton, &[[-MUR, tete + 0.1], [0.0, tete + 0.1], [0.0, pied], [0.9, pied], [0.9, pied - 0.35], [-0.6, pied - 0.35], [-0.6, pied], [-MUR, pied]]);
    for (k, n) in x.plateaux.iter().enumerate() {
        for &d in n.files {
            // Sous le plateau haut, le poteau s'arrête au plateau bas s'il est dessous.
            let au_sol = k + 1 == x.plateaux.len() || d >= bas[0];
            let (a, b) = (if au_sol { sol(d) } else { x.z(1, s, d) }, x.z(k, s, d) - n.poutre);
            if au_sol {
                v.ligne(Nature::Pieu, &[[d - 0.2, a - 0.4], [d - 0.2, a - 2.0], [d + 0.2, a - 2.0], [d + 0.2, a - 0.4]]);
                v.forme(Nature::Beton, &rect(d - 0.45, d + 0.45, a - 0.4, a + 0.1));
            }
            v.forme(Nature::Beton, &rect(d - x.gabarit.poteau / 2.0, d + x.gabarit.poteau / 2.0, a, b));
            v.poteaux.push([d, a, b].map(r2));
        }
    }

    // Plateaux, garde-corps, voitures nez contre la rive ou contre le garde-corps.
    for (k, (n, &[l, a, b, e])) in x.plateaux.iter().zip(&plateaux).enumerate() {
        v.forme(Nature::Poutre, &[[0.0, a - DALLE], [l, b - DALLE], [l, b - e], [0.0, a - e]]);
        v.forme(Nature::Dalle, &[[0.0, a], [l + 0.1, b], [l + 0.1, b - DALLE], [0.0, a - DALLE]]);
        v.ligne(Nature::Garde, &[[l, b], [l, b + 1.05]]);
        for (i, q) in n.bandes.iter().enumerate().filter(|(_, q)| !q.voie) {
            let voie_apres = n.bandes.get(i + 1).is_some_and(|q| q.voie);
            let (d, sens) = if voie_apres { (q.d0 + 0.25, 1.0) } else { (q.d1 - 0.25, -1.0) };
            v.voiture(d, sens, x.z(k, s, (q.d0 + q.d1) / 2.0));
        }
    }

    // Cotes : route et bandes au-dessus, hauteur libre, façade ; altitudes, mur.
    let zc = haut[1] + 2.3;
    v.cote_horizontale(gauche, re, zc, "Route ");
    let large_plateau = if bas[0] > haut[0] { x.plateaux.len() - 1 } else { 0 };
    for q in x.plateaux[large_plateau].bandes {
        v.cote_horizontale(q.d0, q.d1, zc, "");
    }
    if let Some(l) = limite {
        v.cote_horizontale(large, l, zc, "");
        v.ligne(Nature::Limite, &[[l, zc], [l, z0]]);
    }
    if let Some(voie) = x.gabarit.voie_basse() {
        let d = voie.min(haut[0] - 0.5);
        let (a, b) = (x.z(1, s, d), x.z(0, s, d) - haut[3]);
        v.cote([d, a], [d, b]);
        v.texte(m2(b - a), [d + 0.35, (a + b) / 2.0 - 0.25], 1, "");
    }
    let f = if bas[0] > haut[0] + 0.1 { bas } else { haut };
    let (g, xf) = (sol(f[0]), (f[0] + 1.3).min(d1 - 0.4));
    v.facade = r2(f[2] - g);
    v.ligne(Nature::Garde, &[[f[0], f[2]], [xf + 0.2, f[2]]]);
    v.cote([xf, g], [xf, f[2]]);
    let trop = o.hauteur > 0.0 && f[2] - g > o.hauteur + 0.05;
    v.texte(format!("{} m", m1(f[2] - g)), [xf - 0.35, (g + f[2]) / 2.0], 0, if trop { "exces" } else { "" }).v = true;
    v.texte(format!("Mur {} m", m1(tete - pied)), [-0.8, pied - 0.9], -1, "sol");
    v.texte(m1(route[1]), [route[0] - chaussee / 2.0, route[1] + 0.45], 0, "fort");
    if plateaux.len() > 1 {
        v.texte(m1(bas[1]), [-0.6, bas[1] - 0.25], -1, "sol fort");
    }
    v
}
