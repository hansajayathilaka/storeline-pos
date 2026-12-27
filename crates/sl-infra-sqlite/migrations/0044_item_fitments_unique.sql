-- F04-BR-006: a vehicle is stored once per item. Remove exact repeats (the
-- oldest row stays), then keep them out.
DELETE FROM item_fitments
WHERE id NOT IN (SELECT min(id) FROM item_fitments
                 GROUP BY item_id, is_universal, COALESCE(vehicle_brand_id, 0),
                          COALESCE(vehicle_model_id, 0));

CREATE UNIQUE INDEX uq_item_fitments_vehicle
    ON item_fitments(item_id, is_universal, COALESCE(vehicle_brand_id, 0),
                     COALESCE(vehicle_model_id, 0));
