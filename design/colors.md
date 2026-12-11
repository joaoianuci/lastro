# Lastro colors

One standard for Android (Compose) and macOS (SwiftUI). Screens use the roles below, never a loose color.

## The story

*Lastro* is Portuguese for two things: the ballast at the bottom of a hull that keeps a ship upright, and the reserve that backs a currency. The palette tells that in three layers:

- **Water** (abyss, indigo, tide) is where you sail: background, surfaces and every action.
- **Metal** (copper) is the ballast itself: it marks what has value, such as the token symbol next to a balance. At most one accent per screen.
- **Signals** (green, yellow, red, violet) only report state and never decorate.

The logo says the same: a ring with its lower half filled with water.

## Roles

| Role | Dark | Light | Use for | Do not use for |
|---|---|---|---|---|
| `background` | `#0B1220` | `#F0F2FA` | Window background, behind the glow. | Cards and bars. |
| `surface` | `#111A2C` | `#FFFFFF` | Bars, sheets, dialogs, base of the glass card. | Whole-screen background. |
| `surfaceRaised` | `#1A2540` | `#E4E8F6` | Unselected chip, text field, empty image slot. | Showing selection. |
| `outline` | `#34406A` | `#B9C1DC` | Dividers and decorative borders. | Borders you need to see to use a control. |
| `outlineStrong` | `#7582AD` | `#6C7699` | Field and outlined-button borders. | Dividers. |
| `text` | `#E9ECF7` | `#0B1220` | Main text, titles, values. | |
| `textSecondary` | `#9AA5C4` | `#4F5A78` | Captions, labels, dates, the "WATCH-ONLY" badge. | Errors or warnings. |
| `textDisabled` | `#66718F` | `#8A93AE` | Disabled controls, placeholder text. | Anything that must be read. |
| `primary` | `#9CA6FF` | `#3647E6` | The screen's action, links, selected item, "IN USE". | State or decoration. |
| `onPrimary` | `#0B1220` | `#FFFFFF` | Text and icons on solid `primary`. | |
| `accent` (copper) | `#F2A65A` | `#86510E` | Value: token symbol, balance highlight. | Warning, error, testnet, "sent". It is brand, not state. |
| `success` | `#59D68A` | `#166A39` | Confirmed transaction, "RECEIVED", network responding. | Selected or active (use `primary`). |
| `warning` | `#F2D25C` | `#7A5800` | Needs attention but you can go on: resource above 60%. | An error that blocked the action. |
| `danger` | `#FF8588` | `#AD2328` | Errors, irreversible actions, resource above 85%. | Drawing attention to something that is not a risk. |
| `info` (tide) | `#19C6C8` | `#096769` | Neutral hints and "in progress". | Clickable actions. |
| `testnet` (violet) | `#C3A2FF` | `#6638CC` | Only the test-network marker. | Anything else. |
| `onState` | `#0B1220` | `#FFFFFF` | Text on any solid state color. | |

On macOS `primary` follows the system accent color so native glass buttons stay legible.

**Soft background** (badges, banners, tonal buttons): the color itself at 16% in dark and 12% in light, with text in the full color.

**Glass card**: `surface` at 72% opacity, with a 1 px border (white at 12% in dark, white in light).

**Background glow**: indigo, tide and copper blobs at 20% (dark) and 18% (light). Only `text`, `textSecondary` and `primary` may sit directly on it; state colors go inside a card.

## Contrast

Every text/background pair above was computed with the WCAG 2.x formula: body text is at least 4.5:1 and large text, icons and control borders at least 3:1, in both themes, including the worst case of a card over the center of a glow blob. Examples in dark: `text` on `surface` 14.7, `textSecondary` on `surface` 7.1, `onPrimary` on `primary` 8.3, `danger` on its soft background 5.7.

## Component rules

- **Badge**: text in the role color on its soft background, uppercase, 10 sp semibold. Only six colors: `textSecondary`, `primary`, `success`, `warning`, `danger`, `testnet`.
- **Primary button**: `primary` fill, `onPrimary` text. One per screen.
- **Tonal button**: soft `primary` fill, `text` label.
- **Destructive button**: outlined with `danger` text on the screen; solid `danger` only inside the confirmation sheet.
- **Error banner**: alert icon and text in `danger` on soft `danger`, radius 14. If the user can go on without fixing it, use `warning` in the same shape.
- **Irreversible action**: an "IRREVERSIBLE" badge in `danger` on the action card, plus the solid destructive button in the confirmation. Red always means this or an error.
- **Testnet**: a "TESTNET" badge in `testnet` next to the network name. Violet appears nowhere else.
- **Color never stands alone**: every state also has an icon or a word.

## Without color

- **Radii**: 10 (thumbnail), 14 (image inside a card, banner), 22 (card), capsule (badge, chip, search).
- **Icons**: 1.5 stroke on a 24 grid, round caps and joins, no fill.
- **Spacing**: 4, 8, 12, 16, 24, 32. Card padding 16, screen margin 16.
- **Text**: 11 (caption), 13 (supporting), system defaults for body and titles.
