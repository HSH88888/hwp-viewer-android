import java.nio.file.Files;
import java.nio.file.Paths;

import com.hsh.hwpviewer.HwpCore;

/**
 * JNI 경계 시험 — 앱이 실제로 쓰는 HwpCore.java 를 그대로 호스트 JVM 에서 돌려
 * libhwpviewer.so 와 함께 확인합니다. (안드로이드 런타임이 없는 환경에서의 대체 검증)
 */
public class HwpCoreTest {
    static int failures = 0;

    static void check(String label, boolean ok, String detail) {
        System.out.println((ok ? "PASS " : "FAIL ") + label + (detail == null || detail.isEmpty() ? "" : " :: " + detail));
        if (!ok) {
            failures++;
        }
    }

    static String open(String path) throws Exception {
        byte[] data = Files.readAllBytes(Paths.get(path));
        return HwpCore.nativeOpen(data);
    }

    static int handleOf(String json) {
        int at = json.indexOf("\"handle\":");
        if (at < 0) {
            return 0;
        }
        int start = at + 9;
        int end = start;
        while (end < json.length() && Character.isDigit(json.charAt(end))) {
            end++;
        }
        return Integer.parseInt(json.substring(start, end));
    }

    static String imageIdOf(String json) {
        int at = json.indexOf("\"images\":[{");
        if (at < 0) {
            return null;
        }
        int idAt = json.indexOf("\"id\":\"", at);
        if (idAt < 0) {
            return null;
        }
        int start = idAt + 6;
        int end = json.indexOf('"', start);
        return json.substring(start, end);
    }

    public static void main(String[] args) throws Exception {
        String dir = args.length > 0 ? args[0] : "samples";

        String hwp = open(dir + "/rules.hwp");
        check("hwp open", hwp.contains("\"ok\":true") && hwp.contains("\"format\":\"hwp\""), first(hwp, 90));
        check("hwp handle", handleOf(hwp) > 0, "handle=" + handleOf(hwp));
        check("hwp text", hwp.contains("제1조(명칭)"), "본문 확인");

        String hwpx = open(dir + "/rules.hwpx");
        check("hwpx open", hwpx.contains("\"ok\":true") && hwpx.contains("\"format\":\"hwpx\""), first(hwpx, 90));
        check("hwpx title", hwpx.contains("\"title\":\"회칙(2027)\""), "제목 확인");
        check("hwpx table", hwpx.contains("\"type\":\"table\""), "표 확인");

        String table = open(dir + "/notice.hwp");
        int tableCount = count(table, "\"type\":\"table\"");
        check("notice tables", tableCount > 20, "표 " + tableCount + "개");
        check("notice merged", table.contains("\"cs\":3") || table.contains("\"rs\":3") || table.contains("\"cs\":2"), "병합 셀");

        String photo = open(dir + "/photo.hwpx");
        String imageId = imageIdOf(photo);
        check("photo image id", imageId != null, String.valueOf(imageId));
        int photoHandle = handleOf(photo);
        byte[] image = imageId == null ? null : HwpCore.nativeImage(photoHandle, imageId);
        check("photo image bytes", image != null && image.length > 1000, image == null ? "null" : image.length + " bytes");
        String info = imageId == null ? "" : HwpCore.nativeImageInfo(photoHandle, imageId);
        check("photo image info", info.contains("\"ok\":true") && info.contains("\"w\":"), first(info, 90));

        String form = open(dir + "/form.hwp");
        String formId = imageIdOf(form);
        byte[] rgba = formId == null ? null : HwpCore.nativeImage(handleOf(form), formId);
        check("form bmp -> rgba", rgba != null && rgba.length > 1000, rgba == null ? "null" : rgba.length + " bytes");

        // 없는 그림·없는 handle 은 조용히 null
        check("missing image", HwpCore.nativeImage(photoHandle, "no-such-image") == null, "null 이어야 함");
        check("missing handle", HwpCore.nativeImage(999999, "image1") == null, "null 이어야 함");

        // 오류는 예외가 아니라 JSON 으로
        String broken = HwpCore.nativeOpen(new byte[]{1, 2, 3, 4, 5, 6, 7, 8, 9});
        check("broken file", broken.contains("\"ok\":false") && broken.contains("\"error\":\""), first(broken, 80));
        String empty = HwpCore.nativeOpen(new byte[0]);
        check("empty file", empty.contains("\"ok\":false"), first(empty, 80));

        // 닫은 뒤에는 그림이 사라집니다
        HwpCore.nativeClose(photoHandle);
        check("closed handle", HwpCore.nativeImage(photoHandle, imageId == null ? "x" : imageId) == null, "null 이어야 함");

        // 여러 문서를 동시에 열어도 서로 섞이지 않습니다
        String again = open(dir + "/rules.hwp");
        check("reopen", again.contains("제8조(회비 및 입회비)"), "다시 열기");

        System.out.println(failures == 0 ? "모두 통과" : ("실패 " + failures + "건"));
        if (failures > 0) {
            System.exit(1);
        }
    }

    static String first(String text, int limit) {
        if (text == null) {
            return "null";
        }
        String flat = text.replace('\n', ' ');
        return flat.length() <= limit ? flat : flat.substring(0, limit) + "…";
    }

    static int count(String text, String needle) {
        int total = 0;
        int at = 0;
        while (true) {
            int found = text.indexOf(needle, at);
            if (found < 0) {
                break;
            }
            total++;
            at = found + needle.length();
        }
        return total;
    }
}
