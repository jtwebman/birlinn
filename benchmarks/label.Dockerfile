FROM ubuntu:24.04
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends \
    xvfb xauth xdotool python3-pil fonts-dejavu-core libfontconfig1 libfreetype6 \
    libxkbcommon-x11-0 libxrandr2 libxi6 libxcursor1 libxinerama1 libxfixes3 \
    libvulkan1 mesa-vulkan-drivers && rm -rf /var/lib/apt/lists/*
ENV XDG_SESSION_TYPE=x11 VK_DRIVER_FILES=/usr/share/vulkan/icd.d/lvp_icd.json
WORKDIR /probe
ENTRYPOINT ["xvfb-run", "-a", "-s", "-screen 0 1024x900x24 -nolisten tcp -noreset", "python3", "-B", "label_linux.py"]
