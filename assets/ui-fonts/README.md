# Scoped UI font faces

`Literata-Medium.ttf` is the unmodified Literata 3.103 upright Medium face from
[upstream commit 0c2761b](https://github.com/googlefonts/literata/blob/0c2761b/fonts/ttf/Literata-Medium.ttf).
Its license is [SIL OFL 1.1](../fonts/Literata-LICENSE.txt), the same release/license
as the existing bundled Literata faces.

The graphics renderer registers it under a private alias for the approved 60A
book-context heading. Keep it outside the selectable font-pack directory: adding
it as a sibling of Literata-Regular changes custom UI font weight discovery and
accepted I4.1 control measurements. This face is embedded, not a new Reader font
pack or downloadable dependency.
