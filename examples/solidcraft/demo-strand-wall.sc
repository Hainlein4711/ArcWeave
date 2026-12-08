{
  "format": "solidcraft/81",
  "format_pending": [
    "obj-fan-diagonals"
  ],
  "name": "Untitled",
  "units": "mm",
  "params": [],
  "features": [
    {
      "id": 1,
      "name": "Outline",
      "suppressed": false,
      "type": "sketch",
      "plane": {
        "type": "origin",
        "name": "XY"
      },
      "sketch": {
        "points": [
          {
            "id": "origin",
            "pos": [0.0, 0.0],
            "fixed": true
          },
          {
            "id": "p1",
            "pos": [1.3471114790620886e-15, 22.0],
            "fixed": false
          },
          {
            "id": "p2",
            "pos": [-15.556349186104043, 15.556349186104047],
            "fixed": false
          },
          {
            "id": "p3",
            "pos": [-22.0, 2.6942229581241772e-15],
            "fixed": false
          },
          {
            "id": "p4",
            "pos": [-15.556349186104049, -15.556349186104043],
            "fixed": false
          },
          {
            "id": "p5",
            "pos": [-4.0413344371862654e-15, -22.0],
            "fixed": false
          },
          {
            "id": "p6",
            "pos": [15.556349186104041, -15.556349186104049],
            "fixed": false
          },
          {
            "id": "p7",
            "pos": [22.0, -5.3884459162483544e-15],
            "fixed": false
          },
          {
            "id": "p8",
            "pos": [15.556349186104049, 15.556349186104041],
            "fixed": false
          },
          {
            "id": "c1.center",
            "pos": [0.0, 0.0],
            "fixed": false
          }
        ],
        "curves": [
          {
            "id": "l1",
            "type": "line",
            "a": 1,
            "b": 2,
            "construction": false
          },
          {
            "id": "l2",
            "type": "line",
            "a": 2,
            "b": 3,
            "construction": false
          },
          {
            "id": "l3",
            "type": "line",
            "a": 3,
            "b": 4,
            "construction": false
          },
          {
            "id": "l4",
            "type": "line",
            "a": 4,
            "b": 5,
            "construction": false
          },
          {
            "id": "l5",
            "type": "line",
            "a": 5,
            "b": 6,
            "construction": false
          },
          {
            "id": "l6",
            "type": "line",
            "a": 6,
            "b": 7,
            "construction": false
          },
          {
            "id": "l7",
            "type": "line",
            "a": 7,
            "b": 8,
            "construction": false
          },
          {
            "id": "l8",
            "type": "line",
            "a": 8,
            "b": 1,
            "construction": false
          },
          {
            "id": "c1",
            "type": "circle",
            "c": 9,
            "r": 22.0,
            "construction": true
          }
        ],
        "constraints": [
          {
            "id": "k1",
            "type": "equal",
            "a": 0,
            "b": 1
          },
          {
            "id": "k2",
            "type": "equal",
            "a": 1,
            "b": 2
          },
          {
            "id": "k3",
            "type": "equal",
            "a": 2,
            "b": 3
          },
          {
            "id": "k4",
            "type": "equal",
            "a": 3,
            "b": 4
          },
          {
            "id": "k5",
            "type": "equal",
            "a": 4,
            "b": 5
          },
          {
            "id": "k6",
            "type": "equal",
            "a": 5,
            "b": 6
          },
          {
            "id": "k7",
            "type": "equal",
            "a": 6,
            "b": 7
          },
          {
            "id": "k8",
            "type": "point_on_curve",
            "p": 1,
            "c": 8
          },
          {
            "id": "k9",
            "type": "point_on_curve",
            "p": 2,
            "c": 8
          },
          {
            "id": "k10",
            "type": "point_on_curve",
            "p": 3,
            "c": 8
          },
          {
            "id": "k11",
            "type": "point_on_curve",
            "p": 4,
            "c": 8
          },
          {
            "id": "k12",
            "type": "point_on_curve",
            "p": 5,
            "c": 8
          },
          {
            "id": "k13",
            "type": "point_on_curve",
            "p": 6,
            "c": 8
          },
          {
            "id": "k14",
            "type": "point_on_curve",
            "p": 7,
            "c": 8
          },
          {
            "id": "k15",
            "type": "point_on_curve",
            "p": 8,
            "c": 8
          },
          {
            "id": "k16",
            "type": "coincident",
            "p": 0,
            "q": 9
          }
        ],
        "counters": {
          "c": 1,
          "k": 16,
          "l": 8,
          "p": 8
        }
      }
    },
    {
      "id": 2,
      "name": "Extrude1",
      "suppressed": false,
      "body_names": [
        "StrandWallEnvelope"
      ],
      "requested_body_names": [
        "StrandWallEnvelope"
      ],
      "param_names": [
        "d1"
      ],
      "type": "extrude",
      "sketch": 1,
      "profiles": {
        "type": "all"
      },
      "extent": {
        "distance": "18",
        "convention": "total_distance",
        "direction": "positive"
      },
      "operation": "new_body"
    }
  ],
  "next_id": 4,
  "next_component_color_index": 0,
  "notes": [
    {
      "id": 3,
      "anchor": [0.0, 0.0, 0.0],
      "text": "ARCWEAVE_SPEC_V1\n{\"schema_version\":\"1.0.0\",\"project_name\":\"ArcWeave Demo Strand Wall\",\"generator_id\":\"strand-wall\",\"params\":{\"base_radius_mm\":22.0,\"bottom_layers\":1,\"fields_per_rev\":8,\"height_mm\":18.0,\"line_width_mm\":0.7,\"profile_shape\":\"linear\",\"rounds\":2,\"speed_mm_s\":28.0,\"top_radius_mm\":22.0,\"twist_deg\":30.0},\"machine_profile_id\":\"generic-klipper\",\"tool_assignments\":[{\"tool_id\":0,\"material_profile_id\":\"pla\",\"temp_offset_c\":0.0,\"flow_multiplier\":1.0}],\"output_target\":\"gcode3mf\",\"safety\":{\"collision_check\":true,\"auto_layer_time_slowdown\":true,\"auto_flow_throttle\":true,\"max_segments_limit\":250000}}",
      "hidden": true
    }
  ]
}