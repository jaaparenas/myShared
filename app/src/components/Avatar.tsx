import { avatarColor, initial } from "../lib/avatar";

interface Props {
  id: number;
  nickname: string;
  size?: number;
}

export function Avatar({ id, nickname, size = 32 }: Props) {
  return (
    <span
      className="avatar"
      style={{
        width: size,
        height: size,
        background: avatarColor(id),
        fontSize: Math.round(size * 0.42),
      }}
      aria-hidden="true"
    >
      {initial(nickname)}
    </span>
  );
}
