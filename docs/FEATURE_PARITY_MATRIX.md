# Feature matrix

What SketchCraft can do compared with what the public pages say about painting programs of this kind, with Adobe Fresco as the example.

- What each feature does and when it is accepted: [FUNCTIONAL_SPECIFICATIONS.md](FUNCTIONAL_SPECIFICATIONS.md) (same numbers).
- How it is built: [SYSTEM_ARCHITECTURE.md](SYSTEM_ARCHITECTURE.md) and the engine specs.
- Public sources: letters below, addresses in [SOURCE_PROVENANCE.md](SOURCE_PROVENANCE.md).
- Platform of everything: Windows 11, x86-64. Nothing else was tried.
- Results of the tests: [DEVELOPMENT_LOG.md](DEVELOPMENT_LOG.md).

**States.** *Done*: works, has tests that pass. *Part*: works, but less than the example. *Not built*: there is no button for it either.

**Sources.** S screenshots, U user interface page, B pixel brushes, M mixer brushes, G smudge, Y layers, K masks, W magic wand, Q liquify, X export, – our own idea or common knowledge.

## Done or partly done

| Id | Feature | Source | State | Tests | Limits |
| --- | --- | --- | --- | --- | --- |
| P1 | Home screen | S, U | Done | `from_the_first_screen_to_a_saved_drawing` | – |
| P2 | Rename, duplicate, delete, restore | S | Done | `files_are_never_replaced`, `names` | The menu itself was only looked at |
| P3 | Own file format | – | Done | all of `format.rs`, `random_actions_never_panic`, `quitting_saves_every_drawing_to_its_own_file`, `saving_twice_at_once_makes_one_file_with_the_last_state`, `a_damaged_file_is_not_replaced` | [DOCUMENT_FORMAT_SPEC.md](DOCUMENT_FORMAT_SPEC.md) |
| P4 | Recovery after a crash | – | Done | `a_crash_loses_nothing`, `drawings_survive_a_crash` | Work since the last copy is lost (2 minutes, can be changed) |
| P5 | Several drawings in tabs | – | Done | `unsaved_work_is_never_closed_without_a_question` | One window |
| P6 | Undo and redo | S | Done | every test in `editor.rs`, `history_stays_in_its_memory` | The history is not saved |
| P7 | Settings, shortcuts | S, U | Done | `shortcuts_can_be_changed`, `settings_and_brushes_come_back`, `nothing_to_do_needs_no_new_frames` | English only |
| V1 | Zoom, move, turn, mirror the view | S, U | Done | `views_zoom_and_mirror`, `view_goes_there_and_back` | – |
| V2 | Sharp pixels | – | Done | `view_is_the_same_at_every_level`, `a_part_of_the_view_fits_into_the_whole` | – |
| V3 | Gestures, touch button | U | Done | `fingers_move_the_view_and_undo`, `the_touch_button_turns_the_brush_into_an_eraser` | Simulated input only, no real touch screen |
| B1 | Brush | B, S | Done | `strokes_are_the_same_every_time_and_however_they_arrive`, `a_stroke_has_no_gaps_and_the_right_width`, `a_thin_end_is_the_same_as_painting_everything_again`, picture test | No own pictures as tips |
| B2 | Pressure and speed | B | Part | `a_pen_paints_with_pressure_and_the_palm_does_not`, `pressure_changes_the_width` | No tilt, no turning of the pen. Not tried with a real pen |
| B3 | Library with 27 brushes | B, S | Done | `every_brush_paints_and_no_two_look_the_same`, `brushes_can_be_chosen_changed_and_kept` | No import of brush files of other programs |
| B4 | Brush editor | B, S | Done | `brushes_can_be_chosen_changed_and_kept` | – |
| B5 | Eraser | S | Done | `every_tool_works_with_the_mouse`, `masks` | – |
| B6 | Smudge | G | Done | `smudge_carries_and_mixer_blends` | – |
| B7 | Mixer brushes | M | Part | `smudge_carries_and_mixer_blends` | One color for the whole tip; no loading and cleaning as commands |
| B8 | Colors | S | Done | `color.rs`, `every_tool_works_with_the_mouse` | sRGB only, no CMYK, no color profiles |
| L1 | Layers | Y, S | Done | `layer_operations_can_be_undone`, `layers_with_the_mouse` | – |
| L2 | Groups | Y | Done | `groups_and_moving`, `groups_pass_through_or_stand_alone` | 64 levels |
| L3 | 27 blend modes | S | Done | `known_values`, `every_mode_stays_in_range` | Values may differ a little from other programs |
| L4 | Clipping | Y | Done | `clipping_masks_groups` | – |
| L5 | Masks | K | Done | `masks`, `layers_with_the_mouse` | 8 bits |
| L6 | Merge, flatten | Y | Done | `merging_does_not_change_the_picture` | – |
| S1 | Selections | S, W | Done | `fill_wand_and_clipboard`, `combine_and_bounds` | No selection painted with a brush |
| S2 | Edge of a selection | S | Done | `growing_has_round_corners`, `feather_keeps_the_amount` | – |
| S3 | Actions with a selection | S | Done | `painting_respects_selection_lock_and_transparency`, `copy_and_paste` | – |
| T1 | Transform | S | Done | `moving_a_layer_and_a_selection`, `whole_moves_and_flips_lose_nothing`, `every_tool_works_with_the_mouse` | A selection of a group cannot be moved, only the whole group |
| T2 | Liquify | Q | Done | `liquify`, `push_moves_and_restore_brings_back` | One layer at a time |
| F1 | Fill | S, W | Done | `stays_inside_lines`, `closes_gaps`, `fill_looks_at_reference_layers` | – |
| F2 | Gradient | – | Part | `gradients_and_the_second_color` | Two colors |
| F3 | Shapes | S | Part | `shapes_stay_in_their_box_and_cover_it`, `every_tool_works_with_the_mouse` | Become pixels at once |
| R1 | Square and isometric grid | S | Done | `snapping`, `symmetry_and_grid_from_the_panel` | – |
| R2 | Symmetry | S | Done | `symmetry_paints_every_copy`, `copies_of_a_point` | – |
| I1 | Import of pictures | S | Done | `every_kind_can_be_read_again`, `broken_pictures` | Color profiles are not applied; a note says so |
| I2 | Export | X | Done | `every_kind_can_be_read_again`, `transparency_and_scale` | No PSD, PDF, video |

## Not built

| Feature | Phase | Remark |
| --- | --- | --- |
| Vector brushes, vector layers, SVG | 4 | [Plan](VECTOR_ENGINE_SPEC.md) |
| Watercolor | 5 | [Plan](WATERCOLOR_ENGINE_SPEC.md) |
| Oil with height | 5 | [Plan](OIL_PAINT_ENGINE_SPEC.md) |
| Perspective grid, free ruler | 6 | |
| Text | 6 | |
| Adjustment layers | 3, later | |
| Animation: frames, onion skin, motion along a path, export of video and GIF | 7 | |
| Time-lapse of the drawing | 7 | The history has the data only while the program runs |
| PSD, OpenRaster, PDF, brush files of other programs | 8 | Will not be called compatible before it was tested with real files |
| macOS, Linux, iPad, Android | 9 | |
| Signature of the installer, other languages | 10 | The installer itself is done, see `installer.iss` |
| Cloud, sharing, comments, live streams | – | Needs a service; the program works without one |
| Plugins | – | |
| Generated pictures | – | |
