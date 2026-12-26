//! Ce qui se compare d'un type de parc à l'autre sur une même parcelle : places, terre, murs, hauteur.

use crate::conformite::Statut;
use crate::model::Site;
use serde::Serialize;

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct Bilan {
    pub places: usize,
    /// Terre à déplacer, déblai, remblai et fouille d'un parc enterré (m³) ; inconnue sans relief.
    pub terre: Option<f64>,
    /// Terre retenue par le plus haut des murs, comme si aucun talus ne l'adoucissait (m).
    pub mur: Option<f64>,
    /// Du plus haut plancher au sol fini (m), pour un parc hors sol.
    pub hauteur: Option<f64>,
    /// Voie trop haute (> 0) ou trop basse à toutes les entrées, sans rampe pour la rejoindre (m).
    pub voie: Option<f64>,
    /// Ce que le parc prend aux parcelles voisines (m²).
    pub voisins: f64,
    pub ecarts: usize,
    /// Parti retenu par un parc en pente.
    pub parti: String,
    /// Le parc demandé tient dans la parcelle, avec tous ses niveaux.
    pub tient: bool,
    /// Terrain trop plat pour des niveaux de surface : ils seraient tous à la même hauteur.
    pub plat: bool,
}

/// Dénivelé entre deux niveaux de surface en dessous duquel ils n'en font qu'un (m).
const DENIVELE_MIN: f64 = 0.5;

/// Bilan du parc décrit par `site`.
pub fn bilan(site: &Site) -> Bilan {
    let lay = crate::solve(site);
    let mut b = Bilan {
        places: lay.metrics.stalls,
        ecarts: lay.constats.iter().filter(|c| c.statut == Statut::Ecart).count(),
        tient: lay.metrics.stalls > 0,
        ..Default::default()
    };
    if let Some(o) = &lay.pente {
        b.parti = o.nom.clone();
        b.voisins = o.emprises.iter().map(|e| e.1).sum::<f64>().round();
        (b.terre, b.mur, b.hauteur) = (Some(o.deblai + o.remblai), Some(o.mur), Some(o.hauteur));
        return b;
    }
    if let Some(p) = &lay.plateforme {
        let murs = p.liaisons.iter().map(|l| l.hauteur).chain(p.acces.iter().map(|a| a.hauteur));
        (b.terre, b.mur) = (Some(p.deblai + p.remblai), Some(murs.fold(p.amont.max(p.aval), f64::max)));
        // Une seule entrée praticable suffit.
        let reste = p.entrees.iter().min_by(|x, y| x.depassement().total_cmp(&y.depassement()));
        b.voie = reste.filter(|e| e.depassement() > 0.0).map(|e| -e.ecart);
    }
    match &lay.ouvrage {
        Some(o) => {
            if let Some(e) = &o.enterre {
                let fouille = (o.longueur + 2.0 * e.paroi) * (o.largeur + 2.0 * e.paroi) * e.profondeur_totale;
                b.terre = Some((b.terre.unwrap_or(0.0) + fouille).round());
                b.mur = Some(b.mur.unwrap_or(0.0).max(e.profondeur_totale));
                b.tient &= e.acces.pente > 0.0;
            } else {
                // Posé sur la pente, il se voit depuis le bas du terrain.
                let [bas, haut] = [f64::min, f64::max].map(|f| o.moities.iter().map(|m| m.z).fold(0.0, f));
                let vide = o.arrivee.as_ref().map_or(0.0, |a| a.pied.iter().map(|q| a.cote - q[2]).fold(0.0, f64::max));
                b.hauteur = Some((o.niveaux - 1) as f64 * o.hauteur_etage + haut + vide);
                b.mur = b.mur.map(|m| m.max(-bas));
            }
            // Au-delà d'un niveau, il faut des rampes.
            b.tient &= o.niveaux < 2 || !o.implantation.is_empty();
        }
        None => b.tient &= site.plateforme.niveaux.max(1) as usize == lay.plateforme.as_ref().map_or(1, |p| p.niveaux.len().max(1)),
    }
    b.plat = lay.ouvrage.is_none() && lay.plateforme.iter().any(|p| !p.liaisons.is_empty() && p.liaisons.iter().all(|l| l.hauteur < DENIVELE_MIN));
    b.tient &= !b.plat;
    b
}
