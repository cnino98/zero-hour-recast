use super::*;
use crate::skirmish::{Kind, TypeLimit, tests};

#[test]
fn popup_production_reasons_preserve_max_prerequisite_parking_queue_and_money_order() {
    let mut game = tests::game();
    let kind = game.type_for(0, Kind::Factory).unwrap();
    let product = game.type_for(0, Kind::Tank).unwrap();
    // The shared synthetic catalog names every type "Fixture". Native command
    // lookup uses template identity, so give this requested product its own name.
    game.catalog[product].name = "PopupProductionTank".into();
    let producer = game.spawn(kind, 0, [350.0, 250.0], true);
    game.catalog[kind].buildable_objects = vec![game.catalog[product].name.clone()];
    game.players[0].cash = 0;
    assert_eq!(
        game.production_tooltip_status(producer, product),
        Some(ProductionTooltipStatus::Money)
    );
    game.players[0].cash = 10_000;
    for _ in 0..9 {
        game.train(producer, product).unwrap();
    }
    game.players[0].cash = 0;
    let queue = game.entities[producer].queue.len();
    assert_eq!(
        game.production_tooltip_status(producer, product),
        Some(ProductionTooltipStatus::Queue)
    );
    game.catalog[product].build_rules.sciences = vec!["MissingScience".into()];
    assert_eq!(game.production_tooltip_status(producer, product), None);
    game.catalog[product].build_rules.limit = TypeLimit::Count(1);
    assert_eq!(
        game.production_tooltip_status(producer, product),
        Some(ProductionTooltipStatus::Limit)
    );
    game.entities[producer].disabled_status |= 1 << 11;
    assert_eq!(game.production_tooltip_status(producer, product), None);
    assert_eq!(game.entities[producer].queue.len(), queue);
    assert_eq!(game.players[0].cash, 0);
}
