{
  "format": "solidcraft/81",
  "format_pending": [
    "obj-fan-diagonals"
  ],
  "name": "Untitled",
  "units": "mm",
  "params": [
    {
      "name": "d1",
      "expr": "8",
      "unit": "mm",
      "model": true
    }
  ],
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
            "id": "p5",
            "pos": [-11.999999999999998, -20.0],
            "fixed": false
          },
          {
            "id": "p6",
            "pos": [-20.0, -11.999999999999998],
            "fixed": false
          },
          {
            "id": "a1.center",
            "pos": [-12.000000000000002, -12.000000000000002],
            "fixed": false
          },
          {
            "id": "p7",
            "pos": [11.999999999999998, -20.0],
            "fixed": false
          },
          {
            "id": "p8",
            "pos": [20.0, -11.999999999999998],
            "fixed": false
          },
          {
            "id": "a2.center",
            "pos": [12.000000000000002, -12.000000000000002],
            "fixed": false
          },
          {
            "id": "p9",
            "pos": [20.0, 11.999999999999998],
            "fixed": false
          },
          {
            "id": "p10",
            "pos": [11.999999999999998, 20.0],
            "fixed": false
          },
          {
            "id": "a3.center",
            "pos": [12.000000000000002, 12.000000000000002],
            "fixed": false
          },
          {
            "id": "p11",
            "pos": [-11.999999999999998, 20.0],
            "fixed": false
          },
          {
            "id": "p12",
            "pos": [-20.0, 11.999999999999998],
            "fixed": false
          },
          {
            "id": "a4.center",
            "pos": [-12.000000000000002, 12.000000000000002],
            "fixed": false
          },
          {
            "id": "p13",
            "pos": [0.0, 0.0],
            "fixed": false
          }
        ],
        "curves": [
          {
            "id": "l1",
            "type": "line",
            "a": 1,
            "b": 4,
            "construction": false
          },
          {
            "id": "l2",
            "type": "line",
            "a": 5,
            "b": 7,
            "construction": false
          },
          {
            "id": "l3",
            "type": "line",
            "a": 8,
            "b": 10,
            "construction": false
          },
          {
            "id": "l4",
            "type": "line",
            "a": 11,
            "b": 2,
            "construction": false
          },
          {
            "id": "a1",
            "type": "arc",
            "c": 3,
            "a": 2,
            "b": 1,
            "construction": false
          },
          {
            "id": "a2",
            "type": "arc",
            "c": 6,
            "a": 4,
            "b": 5,
            "construction": false
          },
          {
            "id": "a3",
            "type": "arc",
            "c": 9,
            "a": 7,
            "b": 8,
            "construction": false
          },
          {
            "id": "a4",
            "type": "arc",
            "c": 12,
            "a": 10,
            "b": 11,
            "construction": false
          },
          {
            "id": "l5",
            "type": "line",
            "a": 3,
            "b": 9,
            "construction": true
          }
        ],
        "constraints": [
          {
            "id": "k1",
            "type": "horizontal",
            "l": 0
          },
          {
            "id": "k2",
            "type": "horizontal",
            "l": 2
          },
          {
            "id": "k3",
            "type": "vertical",
            "l": 1
          },
          {
            "id": "k4",
            "type": "vertical",
            "l": 3
          },
          {
            "id": "k5",
            "type": "tangent",
            "a": 0,
            "b": 4
          },
          {
            "id": "k6",
            "type": "tangent",
            "a": 3,
            "b": 4
          },
          {
            "id": "k7",
            "type": "radius",
            "c": 4,
            "value": 8.0,
            "param": "d1"
          },
          {
            "id": "k8",
            "type": "tangent",
            "a": 0,
            "b": 5
          },
          {
            "id": "k9",
            "type": "tangent",
            "a": 1,
            "b": 5
          },
          {
            "id": "k10",
            "type": "equal",
            "a": 4,
            "b": 5
          },
          {
            "id": "k11",
            "type": "tangent",
            "a": 1,
            "b": 6
          },
          {
            "id": "k12",
            "type": "tangent",
            "a": 2,
            "b": 6
          },
          {
            "id": "k13",
            "type": "equal",
            "a": 4,
            "b": 6
          },
          {
            "id": "k14",
            "type": "tangent",
            "a": 2,
            "b": 7
          },
          {
            "id": "k15",
            "type": "tangent",
            "a": 3,
            "b": 7
          },
          {
            "id": "k16",
            "type": "equal",
            "a": 4,
            "b": 7
          },
          {
            "id": "k17",
            "type": "midpoint",
            "p": 13,
            "l": 8
          }
        ],
        "counters": {
          "a": 4,
          "k": 17,
          "l": 5,
          "p": 13
        }
      }
    },
    {
      "id": 2,
      "name": "Extrude1",
      "suppressed": false,
      "body_names": [
        "VaseEnvelope"
      ],
      "requested_body_names": [
        "VaseEnvelope"
      ],
      "param_names": [
        "d2"
      ],
      "type": "extrude",
      "sketch": 1,
      "profiles": {
        "type": "all"
      },
      "extent": {
        "distance": "28",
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
      "text": "ARCWEAVE_SPEC_V1\n{\"schema_version\":\"1.0.0\",\"project_name\":\"ArcWeave Demo Wave Vase\",\"generator_id\":\"nonplanar-vase\",\"params\":{\"base_radius_mm\":20.0,\"bottom_layers\":1,\"height_mm\":28.0,\"layer_height_mm\":0.55,\"line_width_mm\":0.7,\"profile_shape\":\"linear\",\"segments_per_rev\":36,\"speed_mm_s\":35.0,\"top_radius_mm\":24.0,\"twist_deg\":60.0,\"wave_amplitude_mm\":1.4,\"wave_count\":4},\"machine_profile_id\":\"generic-klipper\",\"tool_assignments\":[{\"tool_id\":0,\"material_profile_id\":\"pla\",\"temp_offset_c\":0.0,\"flow_multiplier\":1.0}],\"output_target\":\"gcode3mf\",\"safety\":{\"collision_check\":true,\"auto_layer_time_slowdown\":true,\"auto_flow_throttle\":true,\"max_segments_limit\":250000}}",
      "hidden": true
    }
  ]
}