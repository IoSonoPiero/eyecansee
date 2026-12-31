# Graphics card

EyeCanSee draws its window, the photos and the videos with the computer's graphics card. This page says which card it is using, and what to do if EyeCanSee does not start or is slow.

## The card in use

**Help > About EyeCanSee** shows the card in use, whether it is a dedicated or an integrated one, how EyeCanSee draws on it (Vulkan, OpenGL or DirectX 12) and its driver. **Copy (to report a problem)** copies this to the clipboard, to paste it when you tell us about a problem.

If it says **processor (no graphics card)**, EyeCanSee works but is slower, above all with large images, videos and 3D models. Update the graphics card's driver:

- on Windows, from the website of the computer's maker (for a laptop or a ready-made computer) or of the card's maker (Intel, AMD, NVIDIA);
- on Linux, with your distribution's updates (the Mesa packages, or the NVIDIA driver).

On Windows, after the update choose **Vulkan** in **Tools > Options… > Appearance** to try the card again. If the card now draws with DirectX 12, EyeCanSee goes back to it by itself.

## On Windows EyeCanSee closes at every start

The card's Vulkan driver may be stopping it. EyeCanSee draws with DirectX 12, unless **Vulkan** is chosen in the [Options](options.md). If a start with Vulkan stops before the window is shown, start EyeCanSee again: it goes back to DirectX 12 by itself.

If it still does not start, or you have a version older than 0.78, do one of these:

- Search for "environment variables" in the Start menu, add the variable `WGPU_BACKEND` with the value `dx12` to those of your account, and start EyeCanSee again.
- With the installer or the zip, open `%APPDATA%\eyecansee\settings.json` and remove the line `"graphics": "vulkan"`.
- With the copy from the Microsoft Store, choose **Settings > Apps > Installed apps > EyeCanSee > Advanced options > Reset**. This also clears EyeCanSee's settings and thumbnails.

Then update the card's driver, as above.

## On Linux the window does not open

A message says so, with the error. These are the things to check:

- Update the graphics drivers with your distribution's updates (the Mesa packages, or the NVIDIA driver).
- With an NVIDIA card and NVIDIA's own driver, start EyeCanSee without the environment variable `WGPU_BACKEND=gl`.
- Start EyeCanSee from the desktop: a terminal reached over SSH has no screen to open the window on.
