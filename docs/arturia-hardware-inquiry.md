# Consulta técnica sobre KeyLab Essential 61 mk3

**Asunto** — KeyLab Essential 61 mk3, compatibilidad de firmware de desarrollo y recuperación

Hola, equipo de soporte de Arturia.

Estoy desarrollando una integración de RackForge para mi KeyLab Essential 61 mk3. Por ahora ejecuto una aplicación ARM independiente en un emulador. Quisiera saber si disponen de documentación o de un programa para desarrolladores que permita probarla en hardware compatible.

Mi unidad usa la versión 1.2.1. Windows identifica el dispositivo como 1C75:028C tanto en modo normal como en actualización. En este último aparece una única interfaz denominada MCU Flash. Pude entrar y salir del modo de actualización sin escribir en el equipo.

¿Podrían orientarme sobre estos puntos?

1. ¿Hay alguna forma admitida de identificar la revisión de placa, el microcontrolador, la capacidad de flash, el número de bancos activos y su orden sin abrir el teclado ni instalar una actualización? ¿Existe un informe de diagnóstico de solo lectura que muestre esos datos?
2. ¿Admiten aplicaciones de terceros mediante MIDI Control Center o alguna herramienta oficial para desarrolladores? ¿Qué requisitos de compatibilidad y arranque se publican? ¿Existe una comprobación previa de aceptación sin borrado ni escritura?
3. ¿Qué zonas están reservadas para el cargador, la configuración y los programas de usuario? Los paquetes publicados de 1.0.9 a 1.2.1 sitúan la aplicación en 0x08007800. ¿Está protegida contra borrado la región anterior durante toda la actualización? ¿El cargador limita las escrituras y el borrado a la aplicación? ¿Dónde guarda los metadatos de arranque?
4. ¿Se puede entrar en modo de actualización con los botones 3 y 4 aunque la aplicación esté ausente o dañada? ¿Qué procedimiento de recuperación recomiendan en ese caso?
5. Si la instalación de aplicaciones independientes no está disponible, ¿ofrecen una API oficial para controlar la pantalla, los botones contextuales y la iluminación manteniendo el firmware original?

Gracias por su ayuda.
