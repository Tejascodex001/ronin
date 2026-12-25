#!/bin/zsh
# sheet.sh name : renders six moods side by side into shots/name.png
cd "${0:A:h}"; W=${W:-150} H=${H:-215} node stills.mjs && python3 -c "
from PIL import Image
i=[Image.open(f'shots/st-{k}.png').convert('RGB') for k in range(6)];w,h=i[0].size;o=Image.new('RGB',(w*6,h))
for k,x in enumerate(i):o.paste(x,(k*w,0))
o.save('shots/$1.png')"
