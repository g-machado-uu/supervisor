#!/usr/bin/env bash
# Builds the user guide, docs/guide/Supervisor-User-Guide.pdf.
#
#   ./build.sh            take fresh screenshots from the app's UI tests,
#                         then typeset
#   ./build.sh --no-shots typeset with the figures already in figures/
#
# Needs: cargo, ImageMagick (magick), rsvg-convert and a TeX Live with
# LuaLaTeX and latexmk. The fonts are the app's own (assets/fonts) and
# Source Serif 4, which TeX Live includes.
set -euo pipefail
cd "$(dirname "$0")"
root=../..
shots=$root/target/guide-shots

if [[ "${1:-}" != "--no-shots" ]]; then
  rm -rf "$shots" && mkdir -p "$shots"
  # One test at a time: rendering many pictures at once can crash some
  # graphics drivers.
  (cd "$root" && SUPERVISOR_SHOTS="$PWD/target/guide-shots" cargo test --release --quiet -- --test-threads=1 >/dev/null)
  # Whole screens, as the tests take them.
  for f in dashboard student calendar timetable 01_create_password 02_data_file_not_found \
           02_add_student_dialog 04_calendar 26_dashboard_private 24_import_dialog student_import \
           34_new_academic_year 43_rar_notes 27_shortcuts 14_postpone_dialog 21_item_menu \
           palette_cream_light palette_paper_light palette_slate_light palette_sage_light \
           palette_cream_dark palette_slate_dark settings_contents_security sidebar_folded \
           50_marking_list 60_copy_emails 71_teaching_editing 72_teaching; do
    cp "$shots/$f.png" figures/
  done
  # Parts of screens: name, source, geometry (width x height + left + top).
  while read -r name src geometry; do
    [[ -z "$name" || "$name" == \#* ]] && continue
    magick "$shots/$src.png" -crop "$geometry" +repage "figures/$name.png"
  done <<'CROPS'
# the details panel beside a list
panel-phd          12_phd_detail                630x860+730+0
panel-placement    09_placement_detail          560x860+800+0
panel-external     panel_fits_external          660x1060+700+1150
panel-marking      51_marking_panel             560x1300+800+0
panel-clash        32_meeting_clash             560x330+800+1480
panel-later        40_remind_me_later           760x560+232+0
panel-reminders    60_student_reminders         560x305+800+555
panel-modules      gif_modules_08               560x860+800+0
export-options     calendar_export_options      720x190+640+0
CROPS
fi

rsvg-convert -f pdf -o figures/icon.pdf $root/packaging/supervisor.svg
version=$(sed -n 's/^version = "\(.*\)"/\1/p' $root/Cargo.toml | head -1)
cat > version.tex <<EOF
\\newcommand{\\version}{$version}
\\newcommand{\\released}{$(LC_ALL=C date +'%B %Y')}
EOF

latexmk -lualatex -interaction=nonstopmode -halt-on-error -outdir=build supervisor-guide.tex >/dev/null \
  || { tail -40 build/supervisor-guide.log; exit 1; }
cp build/supervisor-guide.pdf Supervisor-User-Guide.pdf
echo "docs/guide/Supervisor-User-Guide.pdf ($(pdfinfo Supervisor-User-Guide.pdf | sed -n 's/^Pages: *//p') pages)"
