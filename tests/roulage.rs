//! Une voiture atteint-elle les places ? Entrée dans une pointe de la parcelle, mur au travers du chemin.

use parkimo::geom::{v2, Quad, V2};
use parkimo::layout::Stall;
use parkimo::model::{Layout, Site};
use parkimo::roulage::desservies;

fn place(o: [f64; 2]) -> Stall {
    // Face avant vers le bas : on y entre depuis une allée au sud.
    let p = |x: f64, y: f64| v2(o[0] + x, o[1] + y);
    Stall { q: Quad([p(2.5, 5.0), p(0.0, 5.0), p(0.0, 0.0), p(2.5, 0.0)]), kind: 0, row: 0, idx: 0, perimeter: true, equipped: false }
}

/// Deux allées de 6 m, reliées à l'est par un passage que l'on resserre.
#[test]
fn mur_et_passage() {
    let route = |passage: f64| vec![[0.0, 0.0], [46.0, 0.0], [46.0, 17.0], [0.0, 17.0], [0.0, 11.0], [46.0 - passage, 11.0], [46.0 - passage, 6.0], [0.0, 6.0]].iter().map(|p| v2(p[0], p[1])).collect::<Vec<V2>>();
    let entree = [Quad([v2(0.0, 6.0), v2(0.0, 0.0), v2(3.0, 0.0), v2(3.0, 6.0)])];
    let places = [place([20.0, 6.0]), place([20.0, 17.0])];
    let essai = |passage: f64, murs: &[Quad]| desservies(&places, &[route(passage)], &entree, murs, false);
    assert_eq!(essai(7.0, &[]), [true, true]);
    // Trop étroit pour y tourner : la seconde allée n'est plus desservie.
    assert_eq!(essai(3.0, &[]), [true, false]);
    // Un mur au travers, plus mince que les cases de la grille.
    let mur = |x: f64| Quad([v2(x, 0.0), v2(x + 0.3, 0.0), v2(x + 0.3, 17.0), v2(x, 17.0)]);
    assert_eq!(essai(7.0, &[mur(34.0)]), [true, false]);
    assert_eq!(essai(7.0, &[mur(10.0)]), [false, false]);
}

/// L'entrée au bout d'une pointe : elle se prolonge, droit ou en biais, jusqu'à l'allée.
#[test]
fn entree_dans_une_pointe() {
    for parcelle in [
        vec![[0.0, 0.0], [9.0, -1.0], [13.0, 13.0], [60.0, 20.0], [62.0, 60.0], [-5.0, 58.0], [-3.0, 12.0]],
        vec![[0.0, 0.0], [10.0, 0.0], [10.0, 14.0], [60.0, 14.0], [60.0, 60.0], [0.0, 60.0]],
    ] {
        let mut s: Site = serde_json::from_slice(&std::fs::read("scenarios/rect.json").unwrap()).unwrap();
        s.setbacks = vec![2.0; parcelle.len()];
        s.parcel = parcelle;
        s.entries.truncate(1);
        (s.entries[0].edge, s.entries[0].t) = (0, 0.5);
        let lay: Layout = parkimo::solve(&s);
        assert!(lay.metrics.stalls > 70, "{} places, {:?}", lay.metrics.stalls, lay.warnings);
        assert_eq!(lay.metrics.removed_unreachable, 0);
    }
}
