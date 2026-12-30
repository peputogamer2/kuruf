# Créditos y avisos de terceros — capa Chromium de Kürüf

Kürüf incluye y/o deriva de los siguientes proyectos. Este archivo es la
atribución de la capa Chromium; el `NOTICE` raíz del repositorio (propiedad del
integrador) debe recoger al menos la mención a ungoogled-chromium indicada al
final.

## ungoogled-chromium

- Proyecto: <https://github.com/ungoogled-software/ungoogled-chromium>
- Versión vendorizada: tag `159.0.8154.112-1` (commit
  `f14b2da7fafc8546ae2b303fcbb5df360ecb04a3`).
- Licencia: **BSD 3-Clause**. Texto completo en
  `chromium/upstream/ungoogled-chromium/LICENSE`:

  > BSD 3-Clause License
  >
  > Copyright (c) 2015-2026, The ungoogled-chromium Authors
  > All rights reserved.
  >
  > Redistribution and use in source and binary forms, with or without
  > modification, are permitted provided that the following conditions are met:
  >
  > 1. Redistributions of source code must retain the above copyright notice, this
  >    list of conditions and the following disclaimer.
  > 2. Redistributions in binary form must reproduce the above copyright notice,
  >    this list of conditions and the following disclaimer in the documentation
  >    and/or other materials provided with the distribution.
  > 3. Neither the name of the copyright holder nor the names of its contributors
  >    may be used to endorse or promote products derived from this software
  >    without specific prior written permission.
  >
  > THIS SOFTWARE IS PROVIDED BY THE COPYRIGHT HOLDERS AND CONTRIBUTORS "AS IS"
  > AND ANY EXPRESS OR IMPLIED WARRANTIES, INCLUDING, BUT NOT LIMITED TO, THE
  > IMPLIED WARRANTIES OF MERCHANTABILITY AND FITNESS FOR A PARTICULAR PURPOSE
  > ARE DISCLAIMED. IN NO EVENT SHALL THE COPYRIGHT HOLDER OR CONTRIBUTORS BE
  > LIABLE FOR ANY DIRECT, INDIRECT, INCIDENTAL, SPECIAL, EXEMPLARY, OR
  > CONSEQUENTIAL DAMAGES (INCLUDING, BUT NOT LIMITED TO, PROCUREMENT OF
  > SUBSTITUTE GOODS OR SERVICES; LOSS OF USE, DATA, OR PROFITS; OR BUSINESS
  > INTERRUPTION) HOWEVER CAUSED AND ON ANY THEORY OF LIABILITY, WHETHER IN
  > CONTRACT, STRICT LIABILITY, OR TORT (INCLUDING NEGLIGENCE OR OTHERWISE)
  > ARISING IN ANY WAY OUT OF THE USE OF THIS SOFTWARE, EVEN IF ADVISED OF THE
  > POSSIBILITY OF SUCH DAMAGE.

Los parches de ungoogled-chromium proceden a su vez de inox-patchset, Iridium
Browser, Bromite, Debian, openSUSE, Ubuntu y contribuciones propias; sus notas
de origen están en `chromium/upstream/ungoogled-chromium/docs/design.md`.

## Chromium

- Proyecto: <https://www.chromium.org/> / <https://chromium.googlesource.com/chromium/src>
- Versión objetivo: `159.0.8154.112`.
- Licencia: BSD 3-Clause (Copyright The Chromium Authors). El árbol de fuentes
  no se vendoriza aquí; se obtiene al compilar. Los avisos de licencia completos
  de Chromium y sus dependencias (V8, Blink, FFmpeg, ICU, etc.) deben incluirse
  en la distribución final mediante el mecanismo de créditos de Chromium
  (`chrome://credits`, `about:credits`; el parche
  `extra/ungoogled-chromium/add-credits.patch` añade créditos a ungoogled).

## Texto propuesto para el `NOTICE` raíz

El integrador puede añadir esta entrada al `NOTICE` del repositorio:

```text
Kürüf incluye parches, scripts de configuración y documentación de
ungoogled-chromium (https://github.com/ungoogled-software/ungoogled-chromium),
Copyright (c) 2015-2026 The ungoogled-chromium Authors, distribuidos bajo la
licencia BSD 3-Clause. El texto completo de la licencia está en
chromium/upstream/ungoogled-chromium/LICENSE.

Kürüf está basado en Chromium (https://www.chromium.org/), Copyright The
Chromium Authors, distribuido bajo la licencia BSD 3-Clause.
```
