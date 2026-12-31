#!/bin/bash
# Makes the videos and sounds here, with the system's ffmpeg (Debian's: it has every encoder). By hand, when
# one's to be added: what's here is in git, as the tests also run where there's no ffmpeg.
#
# Every picture is grey, 8 brighter than the one before (the first is 8), with its top left quarter red. 25 a second, 30 of
# them, a whole one every 10. The sound is nothing for half a second, then a tone.
set -euo pipefail
cd "$(dirname "$0")"
make() { ffmpeg -hide_banner -loglevel error -y "$@"; }
corner='lt(X,W/4)*lt(Y,H/4)' grey='8*(N+1)'
pictures() { # width height
  echo "color=black:s=$1x$2:r=25:d=1.2,format=gbrp,geq=r='if($corner,255,$grey)':g='if($corner,0,$grey)':b='if($corner,0,$grey)'"
}
tone="aevalsrc='if(gte(t,0.5),0.5*sin(2*PI*440*t),0)|if(gte(t,0.5),0.5*sin(2*PI*440*t),0)':s=44100:d=1.2"
tv='scale=out_color_matrix=bt601:out_range=tv,format=yuv420p'
hd='scale=out_color_matrix=bt709:out_range=tv,format=yuv420p'
small=(-f lavfi -i "$(pictures 320 180)" -f lavfi -i "$tone" -vf "$tv" -g 10)
make "${small[@]}" -c:v libx264 -bf 2 -c:a aac h264.mp4
make "${small[@]}" -c:v libx265 -x265-params log-level=error -tag:v hvc1 -c:a aac hevc.mp4
make "${small[@]}" -c:v libvpx -b:v 200k -c:a libvorbis vp8.webm
make "${small[@]}" -c:v libvpx-vp9 -b:v 200k -c:a libopus vp9.webm
make "${small[@]}" -c:v libaom-av1 -cpu-used 8 -b:v 200k -c:a libopus av1.webm
make "${small[@]}" -c:v libx264 -bf 0 -movflags +frag_keyframe+empty_moov+delay_moov -c:a aac fragmented.mp4
make -display_rotation 90 -i h264.mp4 -c copy left.mov
make -display_rotation -90 -i h264.mp4 -c copy right.mov
make "${small[@]}" -c:v libx264 -aspect 4:3 -c:a aac narrow.mp4
# In pieces of 18, 9 and 3 pictures (it's cut at whole ones), as a media server gives one it has converted: its clock begins at
# 1.48 s. The last again, begun anew.
make -i h264.mp4 -c copy -f segment -segment_time 0.4 -segment_format mpegts piece%d.ts
make -i piece2.ts -c copy -copyts -output_ts_offset 100 -f mpegts again.ts
# Big enough for the graphics card.
big=(-f lavfi -i "$(pictures 1280 720)" -vf "$hd" -g 10 -an)
make "${big[@]}" -c:v libx264 -bf 2 big-h264.mp4
make "${big[@]}" -c:v libx265 -x265-params log-level=error big-hevc.mp4
make "${big[@]}" -c:v libvpx-vp9 -b:v 200k big-vp9.webm
make "${big[@]}" -c:v libaom-av1 -cpu-used 8 -b:v 200k big-av1.webm
# Four times as many colours as most graphics cards can do.
make -f lavfi -i "$(pictures 1280 720)" -vf 'scale=out_color_matrix=bt709:out_range=tv,format=yuv444p' -g 10 \
  -c:v libx264 big-odd.mp4
for sound in "mp3 libmp3lame" "flac flac" "wav pcm_s16le" "ogg libopus" "m4a aac"; do
  read -r kind encoder <<< "$sound"
  make -f lavfi -i "$tone" -c:a "$encoder" "sound.$kind"
done
make -i sound.mp3 -f lavfi -i color=red:s=64x64:d=0.04 -map 0 -map 1 -c:a copy -c:v mjpeg \
  -disposition:v attached_pic sound.cover.mp3
# For brighter screens than most, as phones film (HLG). Greys from the left; the fifth is white paper, the last brighter.
make -f lavfi -i "color=black:s=192x64:r=25:d=0.4,format=yuv420p10,geq=lum='64+876*if(lt(X,32),0,if(lt(X,64),0.440,if(lt(X,96),0.581,if(lt(X,128),0.697,if(lt(X,160),0.752,0.850)))))':cb='512':cr='512',setparams=color_primaries=bt2020:color_trc=arib-std-b67:colorspace=bt2020nc:range=tv" \
  -c:v libvpx-vp9 -profile:v 2 -lossless 1 hdr.webm
# AVIF pictures: green, with its top left quarter red and the bottom right one blue; the clear ones are see-through where they
# would be green. (avifenc 1.2: `docker run --rm -v "$PWD:/w" -w /w debian:trixie-slim`, with libavif-bin; ImageMagick here.)
if command -v avifenc > /dev/null; then
  dir="$(mktemp -d)"
  draw() { convert -size "$1x$2" "xc:$3" -fill red -draw "rectangle 0,0 $(($1 / 2 - 1)),$(($2 / 2 - 1))" \
    -fill blue -draw "rectangle $(($1 / 2)),$(($2 / 2)) $1,$2" "PNG32:$dir/$4.png"; }
  draw 160 96 '#00c800' full; draw 160 96 none clear; draw 160 96 yellow two; draw 160 96 '#00c80080' half
  draw 512 256 none large
  avif() { avifenc -q 90 --qalpha 90 -s 8 "$@" > /dev/null; }
  avif "$dir/full.png" still.avif
  avif -d 10 -y 420 --range limited "$dir/clear.png" clear.avif
  avif --premultiply "$dir/half.png" multiplied.avif
  avif --irot 1 --imir 0 "$dir/full.png" turned.avif
  avif --irot 3 "$dir/clear.png" right.avif
  avif --imir 1 "$dir/full.png" mirrored.avif
  avif --clap 80,1,48,1,20,1,0,1 "$dir/full.png" cut.avif
  avif --clap 100,1,60,1,-30,1,-18,1 "$dir/full.png" corner.avif
  avif --grid 2x2 "$dir/large.png" tiles.avif
  avif --fps 5 "$dir/clear.png" "$dir/two.png" "$dir/half.png" moves.avif
  avif --fps 5 --repetition-count 1 "$dir/clear.png" "$dir/two.png" twice.avif
  rm -r "$dir"
fi
