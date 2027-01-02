# Colours, lines and the eyedropper

The properties bar, at the top, holds the style of what you draw: colour, thickness, opacity and the kind of line. It changes with the tool.

![Colours, lines and the eyedropper](../img/editor-props.webp)

## Next object or selected object

The bar starts with one of two labels:

- **Next object:** nothing is selected. The style is for the next object you draw with this tool.
- **Selected object:** the changes go to the selected object, and stay for the next ones of the same kind.

EyeCanSee remembers the last style of each kind of object, even after it is closed. Thicknesses are kept in proportion to the image, so a line looks the same on a small and on a large photo.

## Colours

- Eight ready-made colours: red, orange, yellow, green, blue, purple, black and white. The one in use is ringed.
- **Other colour**: the button after them opens a colour picker. It is ringed when the colour in use is not one of the eight.
- Rectangles, ellipses and speech bubbles have two rows: **Border:** and **Fill:**. The fill can also be none (the white square crossed out in red).
- A speech bubble also has the colour of its **Letters:**.
- Beside each colour there is its eyedropper.

## Thickness, size and opacity

- **Thickness**: how thick lines and borders are, in pixels of the image. For a magnifier, 0 means no border.
- **Size**: for texts, step numbers and stamps.
- **Opacity**: from 5% to 100%. For a spotlight the slider is called **Intensity**: how dark the rest gets.
- The highlighter and the cover box have no thickness: they are as large as you drag them. The cover box has no opacity: it is always solid.

## Lines

Lines, arrows, freehand strokes, rectangles and ellipses can be ![Solid](icon://line-solid) **Solid**, ![Dashed](icon://line-dashed) **Dashed** or ![Dotted](icon://line-dotted) **Dotted**.

## The eyedropper

![Eyedropper](icon://pipette) takes a colour from the image, including what is drawn on it. The colour taken goes to the one the eyedropper is beside: the border, the fill, the letters of a speech bubble, the outline or the background of a text. When there is no fill, its eyedropper turns it on.

1. Click the eyedropper beside the colour to change, or press **I** for the first one of the bar.
2. Move over the image. A box by the pointer shows a magnifier with the pixels around it (the one taken is framed), the new colour over the one in use, and its hex, RGB and HSL codes.
3. Choose **1 px**, **3×3** or **5×5**: one pixel, or the average of the pixels around it.
4. Click. The colour goes beside the eyedropper that is on, its hex code goes to the clipboard, and the status bar shows its codes for a few seconds.

Esc cancels. With a drawing tool, **Alt + click** takes a colour at once, for the first one of the bar, and keeps the tool.

## Colours taken

![Colours taken](../img/editor-taken.webp)

The button after the colours shows the last colour taken. Open it for the list of the last ten, the newest at the top; they stay after EyeCanSee is closed.

- Click a value to copy it as it is written: hex, RGB or HSL.
- **Border**, **Fill**, **Letters**: use the colour there. With a single colour there is **Use**.
- **Clear** takes all the colours off the list.
- With the keyboard: **Enter** on the button opens the list, **Tab** and **Shift + Tab** go through it, **Enter** copies the value or uses the colour, **Esc** closes the list.

## Colours from anywhere on the screen

- **Linux**: the button of an eyedropper opens the system's colour picker, to take a colour from anywhere on the screen; **Shift + I** does the same for the first colour of the bar. **I** takes it on the image, with the box.
- **Windows**: the eyedropper takes a colour from the image. To take one from elsewhere on the screen, press the mouse button on the image and release it where the colour is; the box shows the colour under the pointer.

The eyedropper is in the bar only where there is a colour to choose: not with Select when nothing is selected, not for a spotlight, a filter or a pasted piece, not with Rotate and crop.
