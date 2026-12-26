//! Parc en plateaux sur un terrain en pente, desservi par une route (étude de type « Pente »).
//!
//! Le plateau haut est de plain-pied avec la route ; un plateau bas, sous lui, se gagne par une rampe
//! au bout du parc. Tout part de la file posée au bord de la route : une coupe, une trame, puis les
//! places, la rampe, les poteaux et la terre en découlent. Quatre partis sont étudiés côte à côte.

mod coupe;
pub(crate) mod lieu;
mod parc;
mod recherche;
mod volumes;

use crate::geom::{signed_area, v2, Quad, V2};
use crate::layout::{KIND_IRVE, KIND_PMR, KIND_PMR_IRVE, KIND_STD};
use crate::model::{Layout, Metrics, Site, StallOut, P2};
use crate::normes::{accessibilite, nf, ps};
pub use coupe::{CoupeOut, Nature};
use lieu::Lieu;
pub use parc::esquisse;
use parc::{portee, Gabarit, Parc, Usage};
use serde::{Deserialize, Serialize};

/// Réglages de l'étude. Les dimensions des places et des voies sont celles des paramètres généraux.
#[derive(Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Pente {
    pub actif: bool,
    /// Tronçons de route autour de la parcelle ; le parc prend celui qui passe devant l'accès. Sans
    /// eux, la route longe la parcelle du côté de l'accès.
    pub routes: Vec<TronconIn>,
    /// Parcelles voisines.
    pub voisins: Vec<VoisinIn>,
    /// Bâtiments existants à garder.
    pub batis: Vec<Vec<P2>>,
    /// Places demandées ; 0 = le plus possible.
    pub places: usize,
    /// Largeur de la route devant le parc, élargie s'il le faut (m).
    pub largeur_route: f64,
    /// Places entre deux portiques.
    pub travee: u32,
    /// Portée maximale (m).
    pub portee: f64,
    /// Hauteur à l'égout admise par le plan d'urbanisme (m) ; 0 = non contrôlée.
    pub hauteur: f64,
    /// Recul par rapport aux limites voisines (m).
    pub recul: f64,
    /// Pente maximale de la rampe (fraction), 18 % au plus.
    pub rampe_max: f64,
    /// Trottoir de la rampe (m), 0,90 m au moins : il tient lieu d'escalier (PS 13, § 9).
    pub trottoir: f64,
    /// Hauteur d'étage voulue (m) ; 0 = la plus basse qui laisse 2,20 m libres sous les poutres.
    pub etage: f64,
    /// Côté des poteaux (m).
    pub poteau: f64,
    /// Parti montré ; absent = le mieux placé.
    pub parti: Option<Parti>,
    /// Position voulue du parc ; absente = la meilleure le long de la route.
    pub file: Option<FileIn>,
}

/// Position donnée par le concepteur : les deux bouts de la façade sur la route. Le parc s'y pose au
/// plus près, à un nombre entier de portiques.
#[derive(Deserialize, Clone, Copy, Debug)]
pub struct FileIn {
    pub p: [P2; 2],
    /// Bout qui reste en place quand l'autre est tiré ; absent : tout se déplace.
    #[serde(default)]
    pub fixe: Option<usize>,
}

impl Default for Pente {
    fn default() -> Self {
        Pente { actif: false, routes: Vec::new(), voisins: Vec::new(), batis: Vec::new(), places: 0, largeur_route: 6.0, travee: 2, portee: 16.0, hauteur: 0.0, recul: 0.0, rampe_max: nf::PENTE_RAMPE_MAX.v, trottoir: esquisse::TROTTOIR, etage: 0.0, poteau: esquisse::POTEAU, parti: None, file: None }
    }
}

impl Pente {
    fn poteau(&self) -> f64 {
        self.poteau.clamp(0.20, 0.80)
    }
    fn travee(&self) -> usize {
        self.travee.clamp(1, 4) as usize
    }
}

/// Tronçon de route : axe et largeur de chaussée (m).
#[derive(Deserialize, Clone, Debug)]
pub struct TronconIn {
    pub axe: Vec<P2>,
    #[serde(default)]
    pub largeur: f64,
}

/// Parcelle voisine : nom au cadastre et contour.
#[derive(Deserialize, Clone, Debug)]
pub struct VoisinIn {
    #[serde(default)]
    pub nom: String,
    pub contour: Vec<P2>,
}

#[derive(Deserialize, Serialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Parti {
    /// Deux plateaux complets superposés.
    Deux,
    /// Une rangée haute prise depuis la route, un plateau complet dessous.
    Balcon,
    /// Une rangée haute prise depuis la route, une rangée et une voie dessous.
    File,
    /// Un plateau complet au niveau de la route.
    Un,
}

impl Parti {
    pub const TOUS: [Parti; 4] = [Parti::Deux, Parti::Balcon, Parti::File, Parti::Un];

    /// Plateau haut et plateau bas, de la route vers l'aval : `p` une rangée de places, `v` une voie.
    fn coupes(self) -> (&'static str, Option<&'static str>) {
        match self {
            Parti::Deux => ("pvp", Some("pvp")),
            Parti::Balcon => ("p", Some("pvp")),
            Parti::File => ("p", Some("pv")),
            Parti::Un => ("pvp", None),
        }
    }

    pub fn nom(self) -> &'static str {
        match self {
            Parti::Deux => "Deux plateaux",
            Parti::Balcon => "Balcon et terrasse",
            Parti::File => "Balcon et file",
            Parti::Un => "Un plateau",
        }
    }
}

/// Bilan d'un parti, pour les comparer.
#[derive(Serialize, Clone, Debug)]
pub struct PartiOut {
    pub parti: Parti,
    pub nom: String,
    pub places: usize,
    pub surface: f64,
    pub hauteur: f64,
    pub terre: f64,
    /// Ce qui ne passe pas : "route", "rampe", "hauteur", "places" ; "terrain" si le parti ne tient nulle part.
    pub manques: Vec<&'static str>,
    /// Le mieux placé des partis étudiés.
    pub conseille: bool,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct NiveauOut {
    pub nom: String,
    /// Rang de sa première place et de la suivante du dernier, dans `Layout::stalls`.
    pub places: [usize; 2],
    pub dalle: [P2; 4],
    pub voies: Vec<[P2; 4]>,
    pub largeur: f64,
    /// Altitudes aux quatre coins de la dalle (m NGF).
    pub altitudes: [f64; 4],
    pub portee: f64,
    pub poutre: f64,
}

/// Point de la rampe : position, altitude, bord gauche et bord droit dans le sens de la descente.
#[derive(Serialize, Clone, Debug, Default)]
pub struct RampeOut {
    pub axe: Vec<P2>,
    pub altitudes: Vec<f64>,
    pub contour: Vec<P2>,
    pub longueur: f64,
    pub pente: f64,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct PoteauOut {
    pub p: P2,
    pub bas: f64,
    pub haut: f64,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct PenteOut {
    pub parti: Option<Parti>,
    pub nom: String,
    pub partis: Vec<PartiOut>,
    /// Bandes de chaque plateau, de la route vers l'aval : largeur, voie ou places.
    pub bandes: Vec<Vec<(f64, bool)>>,
    pub longueur: f64,
    pub trame: f64,
    pub niveaux: Vec<NiveauOut>,
    pub etage: f64,
    /// Largeur de la chaussée existante, et largeur demandée devant le parc.
    pub route: [f64; 2],
    pub axe_route: Vec<P2>,
    /// Accès retenu sur la limite : celui du site, ou le bord de la plus haute des routes voisines.
    pub acces: P2,
    /// Bouts de la façade sur la route, dans l'ordre de la position donnée ou dans le sens de la route, et milieu de l'entrée des voitures.
    pub file: [P2; 2],
    pub porte: P2,
    pub elargissement: Vec<P2>,
    pub entree: Option<[P2; 2]>,
    pub transfert: Option<[P2; 4]>,
    pub rampe: Option<RampeOut>,
    pub escalier: Option<[P2; 4]>,
    pub poteaux: Vec<PoteauOut>,
    pub blocs: usize,
    pub bloc: f64,
    pub mur: f64,
    pub deblai: f64,
    pub remblai: f64,
    pub hauteur: f64,
    pub hauteur_frontale: f64,
    pub hauteur_poteau: f64,
    pub recul: f64,
    /// Ce que le parc, sa rampe et la route élargie occupent chez les voisins : nom de la parcelle,
    /// surface occupée et surface totale (m²).
    pub emprises: Vec<(String, f64, f64)>,
    /// Pente des plateaux (fraction), dévers compris, et plus grand écart avec la route (m).
    pub devers: f64,
    pub ecart_route: f64,
    pub surface: f64,
    /// Plateaux et rampe sans toit (m²).
    pub ciel_ouvert: f64,
    pub couvertes: usize,
    pub ventile: bool,
    pub ouvertures: [f64; 2],
    pub coupes: Vec<CoupeOut>,
}

fn r2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}
/// Une position rendue doit tenir quand elle est redonnée : elle est écrite au micromètre.
fn r6(x: f64) -> f64 {
    (x * 1e6).round() / 1e6
}
fn r3(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}
fn p2(p: V2) -> P2 {
    [r3(p.x), r3(p.y)]
}
fn q4(q: Quad) -> [P2; 4] {
    q.0.map(p2)
}

/// Au-delà de cet écart entre la route et le plateau haut, on n'y gare plus depuis la route (m).
pub const ECART_MAX: f64 = 0.30;

/// Ce qui ne passe pas dans un parti : la route trop raide devant une rangée prise depuis elle, la
/// rampe, la hauteur du plan d'urbanisme, le programme.
fn manques(x: &Parc, o: &Pente) -> Vec<&'static str> {
    let mut v = Vec::new();
    if x.gabarit.haut.iter().all(|b| !b.voie) && x.altitude.ecart > ECART_MAX {
        v.push("route");
    }
    if x.gabarit.bas.is_some() && x.rampe.is_none() {
        v.push("rampe");
    }
    if o.hauteur > 0.0 && x.hauteur(0.5) > o.hauteur + 0.005 {
        v.push("hauteur");
    }
    if x.places().count() < o.places {
        v.push("places");
    }
    v
}

/// Rang d'un parti : d'abord ceux qui passent, puis la capacité, ou le moins de plancher si un
/// nombre de places est demandé.
fn rang(x: &Parc, o: &Pente) -> (usize, f64) {
    let n = x.places().count();
    (manques(x, o).len(), if o.places > 0 && n >= o.places { x.surface() } else { -(n as f64) })
}

pub fn solve(site: &Site, o: &Pente) -> Layout {
    let mut out = Layout::default();
    let lieu = match Lieu::new(site, o) {
        Ok(l) => l,
        Err(e) => {
            out.warnings.push(e);
            return out;
        }
    };
    let parcelle = lieu.parcelle.area();
    out.metrics = Metrics { parcel_area: r3(parcelle), buildable_area: r3(parcelle), ..Default::default() };
    let voulus: Vec<Parti> = if site.params.quick { o.parti.into_iter().collect() } else { Vec::new() };
    let voulus = if voulus.is_empty() { Parti::TOUS.to_vec() } else { voulus };
    let gabarits: Vec<Gabarit> = voulus.into_iter().map(|x| Gabarit::new(x, &site.params, o)).collect();
    let parcs: Vec<Parc> = gabarits.iter().filter_map(|g| recherche::meilleur(&lieu, g, &site.params, o)).collect();
    out.evals = lieu.essais.get();
    let conseille = parcs.iter().min_by(|a, b| {
        let (a, b) = (rang(a, o), rang(b, o));
        a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
    });
    let choix = o.parti.and_then(|x| parcs.iter().find(|a| a.gabarit.parti == x));
    let Some(x) = choix.or(conseille) else {
        let gardes = if o.batis.is_empty() { "" } else { " en gardant les bâtiments existants" };
        out.warnings.push(format!("Aucun parti ne tient sur la parcelle au bord de cette route{gardes}"));
        return out;
    };
    decrire(&mut out, site, x, o);
    if let Some(p) = &mut out.pente {
        p.partis = gabarits
            .iter()
            .map(|g| {
                let x = parcs.iter().find(|x| x.gabarit.parti == g.parti);
                PartiOut {
                    parti: g.parti,
                    nom: g.parti.nom().into(),
                    places: x.map_or(0, |x| x.places().count()),
                    surface: x.map_or(0.0, |x| r2(x.surface())),
                    hauteur: x.map_or(0.0, |x| r2(x.hauteur(0.5))),
                    terre: x.map_or(0.0, |x| r2(x.deblai + x.remblai)),
                    manques: x.map_or(vec!["terrain"], |x| manques(x, o)),
                    conseille: conseille.is_some_and(|c| c.gabarit.parti == g.parti),
                }
            })
            .collect();
    }
    out
}

/// Le parc retenu, traduit en plan.
fn decrire(out: &mut Layout, site: &Site, x: &Parc, o: &Pente) {
    let (c, p) = (x.cadre, &site.params);
    let quad = |s0: f64, s1: f64, d0: f64, d1: f64| q4(Quad([c.pos(s0, d0), c.pos(s1, d0), c.pos(s1, d1), c.pos(s0, d1)]));
    let mut bouts = [c.pos(0.0, 0.0), c.pos(c.l, 0.0)];
    let envers = o.file.map_or(!x.dans_le_sens(), |f| (bouts[1] - bouts[0]).dot(v2(f.p[1][0] - f.p[0][0], f.p[1][1] - f.p[0][1])) < 0.0);
    if envers {
        bouts.reverse();
    }
    let bouts = bouts.map(|q| [r6(q.x), r6(q.y)]);
    let mut sortie = PenteOut {
        parti: Some(x.gabarit.parti),
        nom: x.gabarit.parti.nom().into(),
        longueur: r2(c.l),
        trame: r2(c.travee as f64 * c.m),
        etage: r2(x.etage),
        route: [r2(x.lieu.route.largeur), r2(o.largeur_route)],
        acces: p2(x.lieu.acces),
        axe_route: x.lieu.route.axe.iter().map(|&q| p2(q)).collect(),
        blocs: x.joints.len() + 1,
        bloc: r2(x.bloc),
        mur: r2(x.hauteur_mur()),
        deblai: r2(x.deblai),
        remblai: r2(x.remblai),
        hauteur: r2(x.hauteur(0.5)),
        hauteur_frontale: r2(x.hauteur_frontale()),
        hauteur_poteau: r2(x.poteaux.iter().map(|q| q.z1 - q.z0).fold(0.0, f64::max)),
        recul: r2(x.recul),
        devers: r3(x.altitude.g.hypot(nf::PENTE_PLANCHER_MIN.v)),
        ecart_route: r2(x.altitude.ecart),
        surface: r2(x.surface()),
        ciel_ouvert: r2(c.l * x.largeur() + x.rampe.as_ref().map_or(0.0, |r| signed_area(&r.contour(0.0)).abs())),
        couvertes: x.couvertes(),
        ventile: x.ventile(),
        ouvertures: x.ouverture_pignons().map(r2),
        escalier: x.escalier().map(q4),
        entree: x.entree.map(|e| [p2(c.pos(e[0], 0.0)), p2(c.pos(e[1], 0.0))]),
        file: bouts,
        porte: p2(c.pos(x.entree.map_or(c.l / 2.0, |e| (e[0] + e[1]) / 2.0), 0.0)),
        transfert: Some(quad(x.transfert[0], x.transfert[1], 0.0, p.stall_d)),
        ..Default::default()
    };
    sortie.elargissement = x.elargissement().into_iter().map(p2).collect();
    sortie.emprises = x.emprises();
    sortie.rampe = x.rampe.as_ref().map(|r| RampeOut {
        axe: r.points.iter().map(|q| p2(q.p)).collect(),
        altitudes: r.points.iter().map(|q| r2(q.z)).collect(),
        contour: r.contour(0.0).into_iter().map(p2).collect(),
        longueur: r2(r.longueur),
        pente: r3(r.pente),
    });
    sortie.poteaux = x.poteaux.iter().map(|q| PoteauOut { p: p2(c.pos(q.s, q.d)), bas: r2(q.z0), haut: r2(q.z1) }).collect();

    // Places : niveau haut puis niveau bas.
    for (k, n) in x.plateaux.iter().enumerate() {
        let debut = out.stalls.len();
        for q in n.places.iter().filter(|q| q.usage != Usage::Retournement) {
            out.stalls.push(StallOut { q: q4(x.poly(q)), k: if q.usage == Usage::Adaptee { KIND_PMR } else { KIND_STD }, e: false });
        }
        sortie.bandes.push(n.bandes.iter().map(|b| (r2(b.d1 - b.d0), b.voie)).collect());
        let coins = [(0.0, 0.0), (c.l, 0.0), (c.l, n.largeur), (0.0, n.largeur)];
        sortie.niveaux.push(NiveauOut {
            nom: if k == 0 { "Haut" } else { "Bas" }.into(),
            places: [debut, out.stalls.len()],
            dalle: quad(0.0, c.l, 0.0, n.largeur),
            voies: n.bandes.iter().filter(|b| b.voie).map(|b| quad(0.0, c.l, b.d0, b.d1)).collect(),
            largeur: r2(n.largeur),
            altitudes: coins.map(|(s, d)| r2(x.z(k, s, d))),
            portee: r2(portee(n.files)),
            poutre: r2(n.poutre),
        });
    }
    sortie.coupes = (0..=c.trames).map(|i| coupe::coupe(x, o, c.portique(i))).collect();
    recharge(out, site, c.pos((x.transfert[0] + x.transfert[1]) / 2.0, 0.0), sortie.niveaux[0].places[1]);

    let n = out.stalls.len();
    let compte = |f: &dyn Fn(&StallOut) -> bool| out.stalls.iter().filter(|s| f(s)).count();
    let besoin = |part: f64| if part > 0.0 && n > 0 { ((n as f64 * part) - 1e-9).ceil().max(1.0) as usize } else { 0 };
    let m = &mut out.metrics;
    m.stalls = n;
    m.standard = compte(&|s| s.k == KIND_STD);
    m.pmr = compte(&|s| matches!(s.k, KIND_PMR | KIND_PMR_IRVE));
    m.pmr_required = besoin(p.pmr_ratio);
    m.irve = compte(&|s| matches!(s.k, KIND_IRVE | KIND_PMR_IRVE));
    m.irve_required = besoin(p.irve_ratio);
    m.irve_equipped = compte(&|s| s.e);
    m.irve_equipped_required = bornes(n, p.irve_ratio, p.irve_equip_ratio);
    m.interior_stalls = n;
    m.paved_area = sortie.surface;
    m.m2_paved_per_stall = r2(sortie.surface / n.max(1) as f64);
    m.m2_parcel_per_stall = r2(m.parcel_area / n.max(1) as f64);
    out.angle = r3(c.u.y.atan2(c.u.x).to_degrees().rem_euclid(180.0));
    out.row_aisle = p.aisle;
    if x.gabarit.bas.is_some() && x.rampe.is_none() {
        out.warnings.push("La rampe ne passe pas : le niveau bas est inaccessible".into());
    }
    if (0..=10).all(|i| x.naturel(c.l * i as f64 / 10.0, x.largeur()) > x.z(0, 0.0, 0.0) + 0.5) {
        out.warnings.push("Le terrain monte depuis la route : les plateaux sont creusés dans la pente".into());
    }
    if p.scene {
        out.scene = Some(volumes::scene(x, out));
    }
    out.pente = Some(sortie);
}

fn bornes(n: usize, pre: f64, part: f64) -> usize {
    if n == 0 || pre <= 0.0 || part <= 0.0 {
        return 0;
    }
    (((n as f64 * part) + 1e-9).floor() as usize).max(1)
}

/// Recharge : les places les plus proches des places adaptées, une de celles-ci comprise ; à l'air
/// libre d'abord, sur le niveau haut, celui des `haut` premières places.
fn recharge(out: &mut Layout, site: &Site, pres: V2, haut: usize) {
    let (p, n) = (&site.params, out.stalls.len());
    if p.irve_ratio <= 0.0 || n == 0 {
        return;
    }
    let requis = ((n as f64 * p.irve_ratio) - 1e-9).ceil() as usize;
    let mut ordre: Vec<usize> = (0..n).collect();
    let loin = |s: &StallOut| {
        let c = v2((s.q[0][0] + s.q[2][0]) / 2.0, (s.q[0][1] + s.q[2][1]) / 2.0);
        (c - pres).len()
    };
    ordre.sort_by(|&a, &b| (a >= haut).cmp(&(b >= haut)).then(loin(&out.stalls[a]).total_cmp(&loin(&out.stalls[b]))).then(a.cmp(&b)));
    // Une place adaptée d'abord, puis les places courantes, et les autres places adaptées s'il en faut.
    let (adaptees, courantes): (Vec<usize>, Vec<usize>) = ordre.into_iter().partition(|&i| out.stalls[i].k == KIND_PMR);
    let suite: Vec<usize> = adaptees.iter().take(1).chain(&courantes).chain(adaptees.iter().skip(1)).copied().take(requis).collect();
    let equipees = bornes(n, p.irve_ratio, p.irve_equip_ratio);
    for (rang, i) in suite.into_iter().enumerate() {
        let s = &mut out.stalls[i];
        s.k = if s.k == KIND_PMR { KIND_PMR_IRVE } else { KIND_IRVE };
        s.e = rang < equipees;
    }
}

/// Distance d'évacuation du niveau bas (PS 13) : l'escalier et le trottoir de la rampe sont aux deux
/// bouts, la plus longue est donc la demi-longueur du parc.
pub fn evacuation(o: &PenteOut) -> (f64, f64) {
    let limite = if o.ventile { ps::DISTANCE_DEUX_ISSUES_PSLV.v } else { ps::DISTANCE_DEUX_ISSUES.v };
    (o.longueur / 2.0, limite)
}

/// Pente admise sous une place adaptée.
pub fn devers_admis() -> f64 {
    accessibilite::PMR_DEVERS_MAX.v
}
