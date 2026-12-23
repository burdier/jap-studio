# Flujo 14 in the Piano Roll

Open a pitched MIDI clip, choose **Flujo 14** in the header or inspector and press **Use Flujo 14**. Opening the panel alone leaves playback alone. Use **Original** to compare against the recorded attacks. Choose **Classic** to recall the older four controls. Each clip keeps both sets of settings.

## Start with one phrase

![Four bars in the Piano Roll with Mix at 50%, Direction at Follow 50 and Freedom at 0%. Orange shows recorded velocities and blue shows playback.](../landing/screenshots/flujo-14.png)

1. Try **Mix 50%**, **Direction · Follow 50** and **Freedom 0%**. Listen to the first bar, then click **Original** to compare. In this example, orange shows your recorded attacks and blue shows what plays.
2. If Flujo stresses a note you played softly, move **Direction** toward the center to soften the model's accents. Move past the center toward **Reverse** to flip them. **Follow 100** gives the model its full contrast, even when its accents run counter to yours. Pitch and timing stay in place.
3. Raise **Freedom** and audition another take. Notes starting together share a smooth movement within the shaded range. Playback repeats the same take until you request a new one. The project remembers it.
4. Use **Mix** to blend the two performances. At 0% you hear your original velocities. At 100% you hear only the proposal with your current settings.
5. Choose a **Playing style**. Try **Lyrical phrase** to bring out a melody or **Strong pulse** for a rhythmic part. Each choice sets phrasing, voice balance, accents and chord voicing in a single undo step. Mix, direction, freedom and take stay where you left them. Choosing a style exits Original and uses the current engine.
6. Open **Advanced** to inspect or adjust those four settings. Click a part name to bypass it. Double-click a slider to restore its default. A custom combination stays editable when you close the details. Reset returns Flujo to the first take and leaves Classic intact.

The velocity lane keeps the original notes editable. The second curve follows the played velocity, with a point per note and a mean for each simultaneous attack. The shaded area follows the proposal before Freedom. Hide it to declutter the view. This is a display switch and leaves the sound alone.

The same interpretation feeds audition, playback, bounce and rendered MIDI. Export with **Original** selected to leave out this layer. The project keeps the editable source and the settings. A rendered MIDI file carries the resulting velocities and cannot recover both layers on its own.

## What the shaded band means

It estimates how far a pianist's relative attack might fall from the default proposal. The model reads pitch, start, duration and meter. It has no access to a player's intended phrasing. Similar notes can serve different roles, particularly in repeated figures, crossed voices and arpeggios. The four parts group contributions from the model. They are approximate musical controls.

The range comes from absolute prediction errors after centering each human performance on its own average. Validation notes are grouped by position in the attack (single, bottom, inner or top), predicted contrast (under 8, 8–15 or 16 and above) and duration (shorter than a quarter note or longer, including a quarter note). Each group uses its rounded 75th percentile. On the held-out split, 341,002 of 478,042 aligned note observations fell inside their range at the original settings (71.3%). This measures relative velocity in that corpus. It cannot certify an individual interpretation, describe perceived loudness or predict a player's choice with a fixed probability.

Mix scales the displayed width. Other controls move the proposal while retaining the baseline width as a guide. Freedom uses a repeatable variation within that guide. Neither alternative takes nor custom settings have a separate statistical calibration.

## Implementation and verification

The native predictor uses the browser's **fields** variant with a base velocity of 64. It runs locally with the DAW's tick precision and needs no runtime downloads. The binary asset stores 300 preorder trees. Each little-endian node holds a signed byte for the feature, two signed 16-bit child offsets in nodes, and two 64-bit floats for threshold and value. A negative feature denotes a leaf. The spread coefficients and margin table live in the native predictor.

- Reference model.js SHA-256 is `987b78227427ebfe4e7aa67dd39f9d557774619a55e68269e1f3f48cfc5088fd`.
- Embedded fields.bin SHA-256 is `030b49c02f6c327b1319dfeef9802f38bc7c76828e5ce7dcad02edb58f4d61c4`.
- The motion tests include a frozen browser result, direction changes, original and Classic recall, take repeatability, project round-trip and MIDI export. The chord accent tests cover the Classic voicing controls.
