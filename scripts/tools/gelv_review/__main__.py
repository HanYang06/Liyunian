"""允许 `python -m tools.gelv_review` 直接运行命令行。"""

from tools.gelv_review.cli import main

if __name__ == "__main__":
    raise SystemExit(main())
