//! Native search-list cleanup releases transient INFO while obstacle and mobile
//! claims retain the original allocation's indexed coordinates.
use crate::grid::SearchResult;
use crate::skirmish::Skirmish;
use std::sync::Arc;

impl Skirmish {
    pub(in crate::skirmish) fn finish_path_search(
        &mut self,
        mut result: SearchResult,
    ) -> SearchResult {
        for (node, coordinate) in result.info_cleanup.drain(..) {
            if self.occupancy.claim_info(node) {
                Arc::make_mut(&mut self.occupancy.infos).insert(node, coordinate);
                self.occupancy
                    .release_info(node, self.navigation.layer_obstacle(node));
            }
        }
        for (node, info) in result.retained_infos.drain(..) {
            if self.occupancy.claim_info(node) {
                Arc::make_mut(&mut self.occupancy.infos).insert(node, info);
            }
        }
        result
    }
}

#[cfg(test)]
mod query_tests {
    use crate::skirmish::{Kind, tests::game};

    #[test]
    fn searched_building_infos_survive_removal_until_the_clear_cell_is_searched_again() {
        let mut game = game();
        for id in 0..game.entities.len() {
            game.destroy_maintenance_object(id);
        }
        game.process_update_destruction();
        assert!(game.entities.iter().all(|actor| !actor.exists()));
        let building = game.type_for(0, Kind::CommandCenter).unwrap();
        let tank = game.type_for(0, Kind::Tank).unwrap();
        let producer = game.spawn(building, 0, [285.0, 305.0], true);
        let actor = game.spawn(tank, 0, [285.0, 305.0], true);
        game.rebuild_navigation();
        let result = game.movement_path_counted(actor, [285.0, 305.0], [455.0, 305.0]);
        let route = result.route.expect("native tunneling leaves the producer");
        let retained = *route
            .raw
            .iter()
            .find(|&&node| {
                game.navigation.layer_obstacle(node)
                    && !game.occupancy.positions.contains_key(&node)
                    && !game.occupancy.goals.contains_key(&node)
            })
            .expect("searched obstacle cell without mobile claims");
        let info = game.occupancy.infos[&retained];
        assert!(info.cost >= 1000);
        assert!(info.total >= info.cost);
        game.entities[producer].health = 0.0;
        game.rebuild_navigation();
        assert!(!game.navigation.layer_obstacle(retained));
        assert_eq!(game.occupancy.infos[&retained].cost, info.cost);
        assert_eq!(game.occupancy.infos[&retained].total, info.total);
        let goal = game.path_position(actor, retained.cell);
        let result = game.movement_path_counted(actor, [285.0, 305.0], goal);
        assert!(result.route.is_some());
        assert!(!game.occupancy.infos.contains_key(&retained));
    }
}
#[cfg(test)]
mod tests;
