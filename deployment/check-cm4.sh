#!/usr/bin/env bash
# Static, offline check of routing for ONE pinned set of Pi 4 firmware DT files.
# This does not touch a physical board, storage image, network or endpoint.
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)
src=$(realpath "${1:?directory containing bcm2711-rpi-cm4.dtb and three .dtbo files}")
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
cd "$work"
echo 'CM4002016 | raspberrypi/firmware 65b6a5a78b5b8e9e9f1832ade0bb8749bca72c98 | static overlay test'
for f in bcm2711-rpi-cm4.dtb qca7000.dtbo uart0.dtbo dwc2.dtbo;do cp "$src/$f" .;done
sha256sum -c - <<'EOF'
e8af8e2278bb4a64d41acc8dac886bdc3527ba22fa6ed89d07dea0d2aca0b19e  bcm2711-rpi-cm4.dtb
3e6f8e33e5749bcb2a5c7808b48123e65e88fc465d64ec16b74d50ffe5037e34  dwc2.dtbo
07b46ae20493eb96ee41b12ede8bf61069671a9327883a1feec8bf9c17006c75  qca7000.dtbo
426e6f5d0a2291b4ae6c2d4fec91ca5d67e3c6b8aad072e3d7461463f494e82f  uart0.dtbo
EOF
cfg="$here/cm4-config.txt"
grep -Fxq 'dtoverlay=qca7000,int_pin=25,speed=8000000' "$cfg"
grep -Fxq 'dtoverlay=uart0' "$cfg"
grep -Fxq 'dtoverlay=dwc2,dr_mode=peripheral' "$cfg"
# libfdt does not implement Raspberry Pi firmware options. Resolve the known
# parameters explicitly in private copies, checking the targets and defaults.
n=/fragment@1/__overlay__/qca7000@0
ip=/fragment@2/__overlay__/eth1_pins
test "$(fdtget -ti qca7000.dtbo "$n" interrupts)" = '23 1'
test "$(fdtget -ti qca7000.dtbo "$ip" brcm,pins)" = 23
test "$(fdtget -ti qca7000.dtbo "$n" spi-max-frequency)" = 12000000
fdtput -ti qca7000.dtbo "$n" interrupts 25 1
fdtput -ti qca7000.dtbo "$n" spi-max-frequency 8000000
fdtput -ti qca7000.dtbo "$ip" brcm,pins 25
test "$(fdtget -ts dwc2.dtbo /fragment@0/__overlay__ dr_mode)" = otg
fdtput -ts dwc2.dtbo /fragment@0/__overlay__ dr_mode peripheral
# The RasPi override/symbol metadata for the USB fragment is not understood by
# generic fdtoverlay. Retain __fixups__ and all properties of the USB fragment.
fdtput -r dwc2.dtbo /__overrides__ /__local_fixups__ /__symbols__
fdtoverlay -i bcm2711-rpi-cm4.dtb -o merged.dtb qca7000.dtbo uart0.dtbo dwc2.dtbo
readprop() { fdtget -t"$1" merged.dtb "$2" "$3"; }
require_prop() {
  got=$(readprop "$1" "$2" "$3")
  test "$got" = "$4" || { echo "$2 $3 got $got, want $4" >&2; exit 1; }
  echo "$2  $3 = $got"
}
sym() { readprop s /__symbols__ "$1"; }
spi=$(sym spi0)
gpio=$(sym gpio)
uart=$(sym uart0)
usb=$(sym usb)
require_prop s "$spi" status okay
require_prop s "$(sym spidev0)" status disabled
require_prop s "$spi/qca7000@0" compatible qca,qca7000
require_prop s "$spi/qca7000@0" status okay
require_prop i "$spi/qca7000@0" reg 0
require_prop i "$spi/qca7000@0" spi-max-frequency 8000000
require_prop i "$spi/qca7000@0" interrupts '25 1'
require_prop i "$spi/qca7000@0" interrupt-parent "$(readprop i "$gpio" phandle)"
require_prop i "$gpio/spi0_pins" brcm,pins '9 10 11'
require_prop i "$gpio/spi0_cs_pins" brcm,pins '8 7'
require_prop i "$gpio/eth1_pins" brcm,pins 25
require_prop s "$uart" status okay
require_prop i "$gpio/uart0_ovl_pins" brcm,pins '14 15'
require_prop i "$gpio/uart0_ovl_pins" brcm,function 4
require_prop s "$usb" dr_mode peripheral
require_prop s "$usb" status okay
echo 'No overlap in the enumerated assignments. GPIO23 is free for SECC reference readback and GPIO24 is reserved for modem reset.'
echo 'No conclusion on firmware execution, SPI timing, driver probe, modem interoperability, or physical USB enumeration.'
