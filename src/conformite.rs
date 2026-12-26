//! Contrôle de conformité : le plan fini est confronté au référentiel (`normes`) et chaque règle
//! rend un constat. Le contrôle observe : il ne modifie ni les places ni la circulation.

use crate::geom::{v2, Quad};
use crate::layout::adaptee;
use crate::model::{Layout, Programme, Site, P2};
use crate::normes::{accessibilite, irve, nf, ps, urbanisme, Val};
use crate::ouvrage::plateau::Densite;
use crate::ouvrage::{fr2, EnterreOut, Ouvrage, OuvrageOut};
use crate::pente::{evacuation, Pente, PenteOut, ECART_MAX};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Statut {
    Conforme,
    Ecart,
    /// Règle applicable que le plan ne permet pas de trancher : à justifier par le concepteur.
    Info,
}

/// Résultat d'une règle : ce qui est mesuré sur le plan, ce que le texte exige, et sa source.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Constat {
    /// Identifiant stable de la règle (`nf.place.largeur`).
    pub code: String,
    pub libelle: String,
    pub source: String,
    pub statut: Statut,
    pub mesure: Option<f64>,
    pub exige: Option<f64>,
    pub unite: String,
    /// Précision en une phrase, vide si les deux valeurs suffisent.
    pub detail: String,
}

fn r3(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

/// Constat chiffré : conforme si la mesure atteint l'exigence (`au_moins`) ou ne la dépasse pas.
fn chiffre(code: &str, libelle: &str, v: Val, mesure: f64, exige: f64, au_moins: bool) -> Constat {
    let ok = if au_moins { mesure >= exige - 1e-6 } else { mesure <= exige + 1e-6 };
    Constat {
        code: code.into(),
        libelle: libelle.into(),
        source: v.source.into(),
        statut: if ok { Statut::Conforme } else { Statut::Ecart },
        mesure: Some(r3(mesure)),
        exige: Some(r3(exige)),
        unite: v.unite.into(),
        detail: String::new(),
    }
}

/// Constat d'information : règle applicable, à justifier par le concepteur.
fn info(code: &str, libelle: &str, source: &str, detail: &str) -> Constat {
    Constat {
        code: code.into(),
        libelle: libelle.into(),
        source: source.into(),
        statut: Statut::Info,
        mesure: None,
        exige: None,
        unite: String::new(),
        detail: detail.into(),
    }
}

const METRE: &str = "m";

fn metres(source: &'static str) -> Val {
    Val { v: 0.0, unite: METRE, source }
}

fn nombre(source: &'static str) -> Val {
    Val { v: 0.0, unite: "places", source }
}

/// Largeur d'une place, perpendiculairement à son axe : la plus petite du fond et de l'ouverture.
fn largeur(q: &[P2; 4]) -> f64 {
    let d = |a: P2, b: P2| [b[0] - a[0], b[1] - a[1]];
    let axe = d(q[0], q[3]);
    let l = (axe[0] * axe[0] + axe[1] * axe[1]).sqrt().max(1e-9);
    let travers = |v: [f64; 2]| ((v[0] * axe[1] - v[1] * axe[0]) / l).abs();
    travers(d(q[0], q[1])).min(travers(d(q[3], q[2])))
}

pub fn controler(site: &Site, lay: &Layout) -> Vec<Constat> {
    let p = &site.params;
    let places = lay.metrics.stalls;
    let mut out = Vec::new();
    if places == 0 {
        return out;
    }
    let ouvrage = lay.ouvrage.as_ref().zip(site.ouvrage.as_ref());
    let pente = lay.pente.as_ref().zip(site.pente.as_ref());
    if p.programme == Programme::Public {
        dimensions(&mut out, site, lay, ouvrage.is_some() || pente.is_some());
        places_adaptees(&mut out, site, lay);
        pente_des_places(&mut out, lay);
        raccord(&mut out, lay);
        entre_niveaux(&mut out, lay);
        if let Some((o, reglages)) = ouvrage {
            structure(&mut out, site, o, reglages);
        }
        if let Some((o, _)) = pente {
            plateaux(&mut out, site, o);
        }
    } else {
        out.push(info(
            "programme",
            "Programme privatif",
            "NF P 91-120",
            "Règles du parc public non contrôlées (NF P 91-100, accessibilité et sécurité des ERP) ; NF P 91-120 non intégrée",
        ));
    }
    recharge(&mut out, lay);
    match (ouvrage, pente) {
        (Some((o, _)), _) => sous_la_dalle(&mut out, site, o),
        (_, Some((o, reglages))) => projet(&mut out, o, reglages, places),
        _ => parc_exterieur(&mut out, lay),
    }
    out
}

/// Plate-forme et voie : l'écart d'altitude à l'entrée la plus défavorable, que l'accès rattrape avant la dalle ou les places.
fn raccord(out: &mut Vec<Constat>, lay: &Layout) {
    let entrees = lay.plateforme.iter().flat_map(|x| &x.entrees);
    if let Some(e) = entrees.max_by(|a, b| a.depassement().total_cmp(&b.depassement())) {
        let mut c = chiffre("nf.acces.raccord", "Écart avec la voie à l'entrée", metres(nf::PENTE_DEBOUCHE_MAX.source), e.ecart.abs(), e.rattrapable.max(0.05), false);
        if c.statut == Statut::Ecart {
            c.statut = Statut::Info;
            c.detail = format!(
                "Plate-forme {} de la voie : l'accès n'en rattrape que {} m avant {} (5 % sur 4 m, puis 18 %)",
                if e.ecart > 0.0 { "au-dessus" } else { "au-dessous" },
                fr2(e.rattrapable),
                if lay.ouvrage.is_some() { "l'ouvrage" } else { "les places" }
            );
        }
        out.push(c);
    }
}

const POUR_CENT: &str = "%";

/// Parc de surface : pente des rampes, et ce que le plan laisse à étudier le long des murs.
fn entre_niveaux(out: &mut Vec<Constat>, lay: &Layout) {
    let liaisons = || lay.plateforme.iter().flat_map(|x| &x.liaisons);
    let acces = lay.plateforme.iter().filter_map(|x| x.acces.as_ref()).map(|a| a.pente);
    if let Some(pente) = liaisons().filter_map(|l| l.rampe.as_ref()).map(|r| r.pente).chain(acces).reduce(f64::max) {
        let max = nf::PENTE_RAMPE_MAX;
        out.push(chiffre("nf.rampe.pente", "Pente des rampes", Val { unite: POUR_CENT, ..max }, 100.0 * pente, 100.0 * max.v, false));
    }
    if let Some(h) = liaisons().map(|l| l.hauteur).reduce(f64::max) {
        let detail = "Mur, garde-corps et escalier à étudier ; les places adaptées restent au niveau de l'entrée";
        out.push(Constat { mesure: Some(r3(h)), unite: "m".into(), ..info("projet.niveaux", "Dénivelé entre niveaux", "Projet", detail) });
    }
    if let Some(h) = lay.plateforme.iter().filter_map(|x| x.acces.as_ref()).map(|a| a.hauteur).find(|h| *h > 0.5) {
        let detail = "Mur, garde-corps et cheminement piéton depuis la voie à étudier";
        out.push(Constat { mesure: Some(r3(h)), unite: "m".into(), ..info("projet.rampe_acces", "Mur le long de la rampe d'accès", "Projet", detail) });
    }
}

/// Parc en pente : voies, pente des plateaux, rampe, hauteur libre et évacuation du niveau bas.
fn plateaux(out: &mut Vec<Constat>, site: &Site, o: &PenteOut) {
    let pct = |v: Val| Val { unite: POUR_CENT, ..v };
    let desservies = o.niveaux.iter().filter(|n| !n.voies.is_empty()).map(|n| n.places[1] - n.places[0]).max();
    if let Some((n, d)) = desservies.zip(nf::dims_angle(90.0)) {
        let source = metres("NF P 91-100, § 3.1.2");
        out.push(chiffre("nf.allee.double_sens", "Allée à double sens", source, site.params.aisle, nf::allee_double_sens(d.allee, n), true));
    }
    let devers = accessibilite::PMR_DEVERS_MAX;
    out.push(chiffre("acc.pmr.pente", "Pente des places adaptées", pct(devers), 100.0 * o.devers, 100.0 * devers.v, false));
    if o.niveaux.len() < 2 {
        return;
    }
    let libre = nf::HAUTEUR_LIBRE;
    out.push(chiffre("nf.hauteur", "Hauteur libre au niveau bas", libre, o.etage - o.niveaux[0].poutre, libre.v, true));
    let max = nf::PENTE_RAMPE_MAX;
    out.push(match &o.rampe {
        Some(r) => chiffre("nf.rampe.pente", "Pente de la rampe", pct(max), 100.0 * r.pente, 100.0 * max.v, false),
        None => Constat { statut: Statut::Ecart, ..info("nf.rampe.pente", "Rampe", max.source, "Aucune rampe ne passe entre la route et le niveau bas") },
    });
    if o.couvertes as f64 <= ps::SEUIL_COUVERTES.v {
        out.push(info("ps.couvert", "Places couvertes", ps::SEUIL_COUVERTES.source, &format!("{} places couvertes : hors du type PS jusqu'à 10", o.couvertes)));
        return;
    }
    let (distance, limite) = evacuation(o);
    out.push(chiffre("ps.evacuation", "Distance à une issue du niveau bas", metres(ps::DISTANCE_DEUX_ISSUES.source), distance, limite, false));
    let moitie = ps::PSLV_OUVERTURE_FACADES;
    let mut c = chiffre("ps.ventile", "Ouverture des pignons du niveau bas", pct(moitie), 100.0 * o.ouvertures[0].min(o.ouvertures[1]), 100.0 * moitie.v, true);
    if !o.ventile {
        c.statut = Statut::Info;
        c.detail = "Parc couvert qui n'est pas largement ventilé : désenfumage à étudier (PS 18)".into();
    }
    out.push(c);
}

/// Ce que le projet se donne et ce qui l'entoure : places demandées, plan d'urbanisme, terrain, route.
fn projet(out: &mut Vec<Constat>, o: &PenteOut, reglages: &Pente, places: usize) {
    if reglages.places > 0 {
        out.push(chiffre("projet.places", "Places demandées", nombre("Programme du projet"), places as f64, reglages.places as f64, true));
    }
    if !o.emprises.is_empty() {
        let noms: Vec<String> = o.emprises.iter().map(|(nom, prise, tout)| format!("{nom} ({prise:.0} m² sur {tout:.0})")).collect();
        let detail = format!("{} : propriétaire à vérifier, emprise à acquérir s'il y a lieu", noms.join(", "));
        out.push(info("projet.emprise", "Emprise hors de l'étude", "Cadastre", &detail));
    }
    let plu = metres("Plan local d'urbanisme");
    if reglages.hauteur > 0.0 {
        let mut c = chiffre("plu.hauteur", "Hauteur à l'égout", plu, o.hauteur, reglages.hauteur, false);
        c.detail = format!("Hauteur frontale : {} m", fr1(o.hauteur_frontale));
        out.push(c);
    }
    if reglages.recul > 0.0 {
        out.push(chiffre("plu.recul", "Recul des limites voisines", plu, o.recul, reglages.recul, true));
    }
    let haut = &o.niveaux[0];
    // Un plateau reste sous 2 % : il s'écarte d'une route plus raide.
    if o.ecart_route > 0.15 {
        let (statut, detail) = if haut.voies.is_empty() && o.ecart_route > ECART_MAX {
            (Statut::Ecart, "Route trop raide pour y prendre des places : son profil est à reprendre devant le parc")
        } else {
            (Statut::Info, "Raccord à prévoir le long de la route, de plain-pied devant l'entrée")
        };
        out.push(Constat { statut, mesure: Some(o.ecart_route), unite: "m".into(), ..info("projet.plain_pied", "Écart entre la route et le plateau haut", "Relief", detail) });
    }
    if haut.voies.is_empty() {
        let detail = format!("{} places en bataille sur la route élargie : manœuvres à valider avec son gestionnaire", haut.places[1] - haut.places[0]);
        out.push(info("projet.manoeuvre", "Places prises depuis la route", "Voirie", &detail));
    }
    let seuil = urbanisme::SEUIL_OMBRAGE;
    if o.ciel_ouvert > seuil.v {
        let detail = format!("Au-delà de {} m² : la moitié à l'ombre, par des ombrières sur le plateau haut ou des arbres autour, et des eaux pluviales à gérer", seuil.v);
        out.push(Constat { mesure: Some(r3(o.ciel_ouvert)), unite: seuil.unite.into(), ..info("urba.ombrage", "Parc à ciel ouvert", seuil.source, &detail) });
    }
}

/// Pente du terrain naturel sous les places.
fn pente_des_places(out: &mut Vec<Constat>, lay: &Layout) {
    let Some((pentes, sol)) = lay.pentes.as_ref().zip(lay.plateforme.as_ref()).filter(|_| lay.ouvrage.is_none()) else { return };
    // Une plate-forme trop plate n'est pas une faute : l'eau s'évacue par des contre-pentes, à dessiner.
    let mut eau = chiffre("nf.pente.ecoulement", "Pente pour l'écoulement des eaux", Val { unite: "%", ..nf::PENTE_PLANCHER_MIN }, 100.0 * sol.pente, 100.0 * nf::PENTE_PLANCHER_MIN.v, true);
    if eau.statut == Statut::Ecart {
        eau.statut = Statut::Info;
        eau.detail = "À donner par des contre-pentes vers les avaloirs".into();
    }
    out.push(eau);
    for (code, libelle, limite, rang, adaptees) in [
        ("nf.pente.axe", "Pente des places dans leur axe", nf::PENTE_PLACE_AXE_MAX, 0, false),
        ("nf.pente.place", "Plus grande pente des places", nf::PENTE_PLACE_MAX, 1, false),
        ("acc.pmr.pente", "Pente des places adaptées", accessibilite::PMR_DEVERS_MAX, 1, true),
    ] {
        let vues: Vec<f64> = lay.stalls.iter().zip(&pentes.places).filter(|(s, _)| adaptee(s.k) == adaptees).map(|(_, p)| p[rang]).collect();
        let Some(pire) = vues.iter().copied().reduce(f64::max) else { continue };
        let exige = 100.0 * limite.v;
        let mut c = chiffre(code, libelle, Val { unite: "%", ..limite }, pire, exige, false);
        let trop = vues.iter().filter(|&&p| p > exige + 1e-6).count();
        if trop > 0 {
            c.detail = format!("{trop} place{} trop en pente sur {}, sur la plate-forme", if trop > 1 { "s" } else { "" }, vues.len());
        }
        out.push(c);
    }
}

/// Le calcul d'un ouvrage pose la dalle sur un sol plat : le dénivelé du terrain est signalé.
fn sous_la_dalle(out: &mut Vec<Constat>, site: &Site, o: &OuvrageOut) {
    let mesure = |code: &str, libelle: &str, h: f64, detail: &str| Constat { mesure: Some(h), unite: "m".into(), ..info(code, libelle, "Projet", detail) };
    if let Some(m) = o.moities.iter().find(|m| m.z < 0.0) {
        out.push(mesure("projet.demi_plateau_bas", "Demi-plateau bas sous la voie, au rez", -m.z, "Mur contre la terre à étudier, façades fermées sur cette hauteur"));
    }
    let Some((r, [bas, haut])) = site.relief.as_ref().and_then(|r| Some((r, r.extremes(&o.dalle)?))) else { return };
    let detail = if o.arrivee.is_some() { "Le rez est creusé en amont et porté en aval" } else { "Le calcul suppose un terrain plat" };
    let mut c = info("ouvrage.terrain", "Dénivelé du terrain sous la dalle", &format!("{} (IGN)", r.source), detail);
    (c.mesure, c.unite) = (Some(r3(haut - bas)), "m".into());
    out.push(c);
    let Some(a) = &o.arrivee else { return };
    let max = Val { unite: POUR_CENT, ..nf::PENTE_DEBOUCHE_MAX };
    out.push(chiffre("nf.passerelle.pente", "Pente de la passerelle", max, 100.0 * a.pente, 100.0 * max.v, false));
    if a.amont > 0.5 {
        out.push(mesure("projet.mur_amont", "Mur contre la terre", a.amont, "Soutènement à étudier, façade amont sans ouverture sur cette hauteur"));
    }
    if a.aval > 0.5 {
        out.push(mesure("projet.vide_aval", "Vide sous le rez, en aval", a.aval, "Poteaux longs, contreventement et accès des secours à étudier"));
    }
}

/// Places et allées : tableau 2 de la NF P 91-100 pour l'inclinaison du plan (90° en ouvrage).
fn dimensions(out: &mut Vec<Constat>, site: &Site, lay: &Layout, ouvrage: bool) {
    let p = &site.params;
    let angle = if ouvrage { 90.0 } else { p.slant_deg() };
    let Some(d) = nf::dims_angle(angle) else {
        let mut c = info(
            "nf.place.largeur",
            "Largeur des places",
            nf::SOURCE_TAB2,
            &format!("Places à {angle:.0}° : hors du tableau 2, qui va de 45° à 90°"),
        );
        c.mesure = Some(r3(p.stall_w));
        c.unite = METRE.into();
        out.push(c);
        return;
    };
    out.push(chiffre("nf.place.largeur", "Largeur des places", metres(nf::SOURCE_TAB2), p.stall_w, d.larg, true));
    let (profondeur, allee) = if ouvrage { (p.stall_d, p.aisle) } else { (p.row_d(), p.row_aisle()) };
    out.push(chiffre(
        "nf.demi_travee",
        "Place et allée (demi-travée)",
        metres("NF P 91-100, tab. 2 note 2"),
        profondeur + allee,
        d.long + d.allee,
        true,
    ));
    // Une rampe n'est pas une allée : sa largeur suit une autre règle (§ 3.3), que son tracé respecte.
    let rampes: Vec<Quad> = lay.plateforme.iter().flat_map(|x| x.liaisons.iter().filter_map(|l| Some(l.rampe.as_ref()?.q)).chain(x.acces.iter().flat_map(|a| a.troncons()))).map(|q| Quad(q.map(|p| v2(p[0], p[1])))).collect();
    let sur_rampe = |pts: &[P2]| pts.windows(2).any(|w| (1..8).any(|k| { let f = k as f64 / 8.0; let p = v2(w[0][0] + (w[1][0] - w[0][0]) * f, w[0][1] + (w[1][1] - w[0][1]) * f); rampes.iter().any(|q| q.contains(p)) }));
    let etroite = lay.circulation.axes.iter().filter(|a| a.sens == 2 && !sur_rampe(&a.pts)).map(|a| a.w).fold(f64::MAX, f64::min);
    if etroite < f64::MAX {
        out.push(chiffre(
            "nf.allee.double_sens",
            "Allée à double sens",
            metres("NF P 91-100, § 3.1.2"),
            etroite,
            nf::allee_double_sens(d.allee, lay.metrics.stalls),
            true,
        ));
    }
}

/// Places adaptées des ERP : nombre, largeur mesurée sur le plan, longueur.
fn places_adaptees(out: &mut Vec<Constat>, site: &Site, lay: &Layout) {
    let p = &site.params;
    let m = &lay.metrics;
    let (requis, arrete) = accessibilite::places_pmr_erp(m.stalls);
    out.push(chiffre(
        "acc.pmr.nombre",
        "Places adaptées",
        nombre(accessibilite::PMR_PART_ERP.source),
        m.pmr as f64,
        requis as f64,
        true,
    ));
    if arrete {
        out.push(info(
            "acc.pmr.arrete",
            "Places adaptées au-delà de 500 places",
            accessibilite::PMR_MIN_AU_DELA_500.source,
            "Nombre fixé par arrêté municipal, 10 au moins",
        ));
    }
    let etroite = lay
        .stalls
        .iter()
        .filter(|s| adaptee(s.k))
        .map(|s| largeur(&s.q))
        .fold(f64::MAX, f64::min);
    if etroite < f64::MAX {
        // Mesurée au centimètre : les sommets du plan sont arrondis au millimètre.
        let etroite = (etroite * 100.0).round() / 100.0;
        let l = accessibilite::PMR_LARGEUR;
        out.push(chiffre("acc.pmr.largeur", "Largeur des places adaptées", l, etroite, l.v, true));
        let l = accessibilite::PMR_LONGUEUR;
        out.push(chiffre("acc.pmr.longueur", "Longueur des places adaptées", l, p.stall_d, l.v, true));
    }
}

/// Recharge des véhicules électriques : pré-équipement et points de recharge.
fn recharge(out: &mut Vec<Constat>, lay: &Layout) {
    let m = &lay.metrics;
    if m.stalls as f64 > irve::SEUIL_NEUF.v {
        out.push(chiffre(
            "irve.preequipement",
            "Places pré-équipées pour la recharge",
            nombre(irve::PART_PREEQUIPEE.source),
            m.irve as f64,
            irve::pre_equipees(m.stalls) as f64,
            true,
        ));
    }
    if m.stalls as f64 > irve::TRANCHE_BORNE.v {
        out.push(chiffre(
            "irve.bornes",
            "Points de recharge",
            nombre(irve::TRANCHE_BORNE.source),
            m.irve_equipped as f64,
            irve::bornes(m.stalls) as f64,
            true,
        ));
    }
}

/// Parc extérieur : ombrage, ombrières et eaux pluviales, selon la superficie du parc (R. 111-25-7).
/// L'ombre est mesurée par `ombrage` ; les exonérations pour contraintes techniques, patrimoniales
/// ou économiques ne se lisent pas sur un plan et restent à faire valoir par le concepteur.
fn parc_exterieur(out: &mut Vec<Constat>, lay: &Layout) {
    let o = &lay.ombrage;
    if o.surface <= urbanisme::SEUIL_OMBRAGE.v {
        return;
    }
    let pct = |x: f64| (1000.0 * x / o.surface).round() / 10.0;
    let moitie = 100.0 * urbanisme::PART.v;
    let (arbres, ombrieres, total) = (pct(o.arbres), pct(o.ombrieres), pct(o.total));
    let places = lay.metrics.stalls;
    let composition = format!(
        "Arbres {} % (houppiers de {} m à maturité, {} arbres pour {} places), ombrières {} %",
        fr1(arbres), fr1(o.houppier), o.nb_arbres, places, fr1(ombrieres)
    );
    let constat = |code: &str, libelle: &str, source: String, ok: bool, mesure: f64, exige: f64, detail: String| Constat {
        code: code.into(),
        libelle: libelle.into(),
        source,
        statut: if ok { Statut::Conforme } else { Statut::Ecart },
        mesure: Some(mesure),
        exige: Some(exige),
        unite: "%".into(),
        detail,
    };

    // Ombrage sur la moitié du parc : arbres, ombrières, ou un arbre pour trois emplacements.
    let un_pour_trois = o.nb_arbres as f64 * urbanisme::PLACES_PAR_ARBRE.v >= places as f64;
    let (source, detail) = if total < moitie && un_pour_trois {
        (
            format!("{} ; {}", urbanisme::SEUIL_OMBRAGE.source, urbanisme::PLACES_PAR_ARBRE.source),
            format!("{composition}. Obligation remplie par un arbre pour trois emplacements, à canopée large et répartis sur le parc"),
        )
    } else {
        (format!("{} ; {}", urbanisme::SEUIL_OMBRAGE.source, urbanisme::SUPERFICIE), format!("{composition}. Ombre prise à la verticale des houppiers et des ombrières"))
    };
    out.push(constat("urba.ombrage", "Ombrage du parc", source, total >= moitie || un_pour_trois, total, moitie, detail));

    // Ombrières à énergie renouvelable : moitié du parc, procédé mixte, ou exonération par les arbres.
    if o.surface > urbanisme::SEUIL_OMBRIERES.v {
        let mixte = (1000.0 * urbanisme::PART.v * urbanisme::PART_OMBRIERES_MIXTE.v).round() / 10.0;
        let source = urbanisme::SEUIL_OMBRIERES.source.to_string();
        out.push(if ombrieres >= moitie {
            constat("urba.ombrieres", "Ombrières à énergie renouvelable", source, true, ombrieres, moitie, String::new())
        } else if ombrieres >= mixte && total >= moitie {
            let detail = format!("Procédé mixte : ombrières sur au moins {} % du parc, complétées par des arbres jusqu'à la moitié ({} % à l'ombre)", fr1(mixte), fr1(total));
            constat("urba.ombrieres", "Ombrières à énergie renouvelable", source, true, ombrieres, mixte, detail)
        } else if arbres >= moitie {
            let detail = format!("Exonération à faire valoir : les arbres ombragent {} % du parc ({})", fr1(arbres), urbanisme::EXONERATION_ARBRES);
            constat("urba.ombrieres", "Ombrières à énergie renouvelable", source, true, ombrieres, moitie, detail)
        } else {
            let detail = format!(
                "Ombrières sur la moitié du parc, ou sur {} % au moins avec des arbres jusqu'à la moitié ({} % à l'ombre), sauf exonération",
                fr1(mixte), fr1(total)
            );
            constat("urba.ombrieres", "Ombrières à énergie renouvelable", source, false, ombrieres, moitie, detail)
        });
    }

    out.push(info(
        "urba.eaux_pluviales",
        "Gestion des eaux pluviales",
        urbanisme::SEUIL_OMBRAGE.source,
        "Revêtements perméables, noues ou espaces verts d'infiltration sur la moitié de la superficie du parc, à justifier",
    ));
}

/// Nombre à une décimale au plus, virgule française.
fn fr1(x: f64) -> String {
    let s = format!("{:.1}", x);
    s.strip_suffix(".0").unwrap_or(&s).replace('.', ",")
}

/// Parc en ouvrage : poteaux en tête de place, hauteur d'étage, évacuation, compartimentage.
fn structure(out: &mut Vec<Constat>, site: &Site, o: &OuvrageOut, reglages: &Ouvrage) {
    let p = &site.params;
    let tetes = reglages.densite != Densite::Longue || reglages.rives;
    if let Some(d) = nf::dims_angle(90.0).filter(|_| tetes) {
        let v = metres(nf::SOURCE_TAB3);
        match nf::surlargeur_poteau(reglages.retrait.max(0.0)) {
            Some(plus) => out.push(chiffre("nf.poteau.retrait", "Places au droit des poteaux", v, p.stall_w, d.larg + plus, true)),
            None => {
                let mut c = info(
                    "nf.poteau.retrait",
                    "Places au droit des poteaux",
                    nf::SOURCE_TAB3,
                    "Poteau à moins de 0,25 m de l'allée : cas non couvert par le tableau 3",
                );
                c.statut = Statut::Ecart;
                c.mesure = Some(r3(p.stall_w));
                c.unite = METRE.into();
                out.push(c);
            }
        }
    }
    out.push(chiffre(
        "nf.hauteur",
        "Hauteur d'étage",
        metres(nf::HAUTEUR_LIBRE.source),
        o.hauteur_etage,
        o.plancher.hauteur_min,
        true,
    ));
    if let Some(ev) = &o.evacuation {
        let mut c = chiffre(
            "ps.evacuation",
            "Distance à un escalier",
            metres(ps::DISTANCE_DEUX_ISSUES.source),
            ev.distance_max,
            ev.limite_deux,
            false,
        );
        if ev.hors > 0 {
            c.statut = Statut::Ecart;
            c.detail = format!("{} places au-delà de la distance admise", ev.hors);
        }
        out.push(c);
    }
    // Une bande piétonne se prend dans l'allée : ce qui reste doit suffire à la manœuvre.
    if let Some((x, d)) = o.pietons.as_ref().zip(nf::dims_angle(90.0)) {
        out.push(chiffre("nf.allee.bande", "Allée hors bande piétonne", metres(nf::SOURCE_TAB2), p.aisle - x.largeur, d.allee, true));
    }
    // Largement ventilé : deux façades opposées ouvertes à moitié, à moins de 75 m, et 5 % du plancher.
    if let Some(x) = o.enveloppe.as_ref().filter(|_| reglages.largement_ventile) {
        let mut c = chiffre("ps.ventile", "Ouvertures en façade", Val { unite: POUR_CENT, ..ps::PSLV_OUVERTURE_FACADES }, 100.0 * x.ouvert.unwrap_or(0.0), 100.0 * ps::PSLV_OUVERTURE_FACADES.v, true);
        if x.ouvert.is_none() {
            c.detail = "Façades opposées à 75 m ou plus : le parc n'est pas largement ventilé".into();
        } else if x.surface < ps::PSLV_OUVERTURE_PLANCHER.v * o.surface - 1e-9 {
            c.statut = Statut::Ecart;
            c.detail = format!("Ouvertures de {:.0} m² : moins de 5 % de la surface du niveau (PS 3)", x.surface);
        } else if c.statut == Statut::Ecart {
            c.detail = "Le parc n'est pas largement ventilé : ouvrir davantage deux façades opposées, ou retenir 40 et 25 m pour les escaliers".into();
        }
        out.push(c);
    }
    if let Some(e) = &o.enterre {
        return sous_sol(out, o, e);
    }
    let seuil = ps::COMPARTIMENT;
    let mut c = chiffre("ps.compartiment", "Surface d'un niveau", seuil, o.surface, seuil.v, false);
    if c.statut == Statut::Ecart {
        c.statut = Statut::Info;
        c.detail = "Niveau de plus de 3 000 m² : recoupement en compartiments à prévoir".into();
    }
    out.push(c);
}

/// Parc enterré : rampe d'accès, sas, compartiments, sprinkleurs, désenfumage, tenue au feu, sol.
fn sous_sol(out: &mut Vec<Constat>, o: &OuvrageOut, e: &EnterreOut) {
    let max = nf::PENTE_RAMPE_MAX;
    out.push(if e.acces.pente > 0.0 {
        chiffre("nf.rampe.pente", "Pente de la rampe d'accès", Val { unite: POUR_CENT, ..max }, 100.0 * e.acces.pente, 100.0 * max.v, false)
    } else {
        Constat { statut: Statut::Ecart, ..info("nf.rampe.pente", "Rampe d'accès", max.source, "Aucune rampe ne relie R-1 au sol") }
    });
    let mut c = info("ps.sas", "Sas des escaliers et des ascenseurs", ps::SAS.source, "Un sas de 3 m² au moins à chaque niveau, portes E 30-C");
    c.statut = if e.sans_sas > 0 { Statut::Ecart } else { Statut::Conforme };
    if e.sans_sas > 0 {
        c.detail = format!("{} cage{} sans sas, faute de place voisine libre", e.sans_sas, if e.sans_sas > 1 { "s" } else { "" });
    }
    out.push(c);
    let seuil = if e.sprinkleurs { ps::COMPARTIMENT_SPRINKLE } else if e.compartiments > 1 { ps::COMPARTIMENT } else { ps::COMPARTIMENT_NIVEAU };
    let mut c = chiffre("ps.compartiment", "Surface d'un compartiment", seuil, o.surface / e.compartiments.max(1) as f64, seuil.v, false);
    let recoupe = e.compartiments < 2 || !e.portes.is_empty();
    if !recoupe {
        c.statut = Statut::Ecart;
        c.mesure = Some(r3(o.surface));
        c.detail = "Aucune file ne reçoit le mur de recoupement sans couper une rampe".into();
    } else if e.compartiments > 1 {
        c.detail = format!("{} compartiments par niveau en moyenne, murs EI 60 et portes E 60-C", e.compartiments);
    }
    out.push(c);
    let n = ps::NIVEAUX_SANS_SPRINKLEURS;
    let mut c = info("ps.sprinkleurs", "Sprinkleurs", n.source, "");
    c.statut = Statut::Conforme;
    c.detail = if e.sprinkleurs_exiges { "Exigés à tous les niveaux au-delà de deux, et retenus" } else if e.sprinkleurs { "Retenus, sans être exigés jusqu'à deux niveaux" } else { "Non exigés jusqu'à deux niveaux" }.into();
    out.push(c);
    let q = ps::DESENFUMAGE[usize::from(e.sprinkleurs)];
    let mut c = info(
        "ps.desenfumage",
        "Désenfumage mécanique",
        q.source,
        &format!("Extraction de {:.0} m³/h par véhicule, amenée d'air de {:.0} m³/h ; gaines à 8 m/s, à confirmer", q.v, e.amenee),
    );
    (c.mesure, c.unite) = (Some(r3(e.extraction)), q.unite.into());
    if !e.manque.is_empty() {
        c.statut = Statut::Ecart;
        c.detail = format!("Aucune place pour {}", e.manque.join(", "));
    }
    out.push(c);
    let feu = ps::FEU[usize::from(e.sprinkleurs)];
    out.push(Constat { mesure: Some(feu.v), unite: feu.unite.into(), ..info("ps.feu", "Tenue au feu", feu.source, "Porteurs et planchers, à vérifier par le bureau d'études") });
    out.push(Constat {
        mesure: Some(e.profondeur_totale),
        unite: "m".into(),
        ..info("sol.fouille", "Profondeur sous le terrain", "Étude géotechnique", &format!("Paroi de {} m et nappe à confirmer par une étude de sol", format!("{:.2}", e.paroi).replace('.', ",")))
    });
}
