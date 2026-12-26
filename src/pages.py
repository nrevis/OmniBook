"""Entry point appended to page_images.py for the isolated reader process."""
from pathlib import Path

src, dest, page = Path(sys.argv[1]), Path(sys.argv[2]), int(sys.argv[3]) - 1
print(draw_page(src, dest, page)[0])
