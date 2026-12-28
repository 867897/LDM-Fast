"""Douyin-only yt-dlp extractor override for the web detail signature.

The signed request follows the independently tested approach in
https://github.com/yt-dlp/yt-dlp/pull/17826 (Unlicense contribution).
Keep this plugin separate so other sites continue to use the pinned yt-dlp.
"""

import hashlib
import json
import time
import uuid
from urllib.parse import urlencode

from yt_dlp.extractor.tiktok import DouyinIE as BuiltinDouyinIE
from yt_dlp.utils import ExtractorError
from yt_dlp.utils.traversal import traverse_obj


class LDMDouyinIE(BuiltinDouyinIE, plugin_name='ldm_douyin'):
    _AID = 6383
    _SEC_SALT = 'A96D855A08C0A9707F8BEF0D9A527E4E'

    def _prepare_session(self):
        cookies = self._get_cookies(self._WEBPAGE_HOST)
        if 'passport_csrf_token' not in cookies:
            self._set_cookie('.douyin.com', 'passport_csrf_token', uuid.uuid4().hex)
        if 'ttwid' not in cookies:
            self._request_webpage(
                f'{self._WEBPAGE_HOST}ttwid/register', None,
                data=json.dumps({'aid': self._AID, 'service': 'www.douyin.com'}).encode(),
                headers={'Content-Type': 'application/json'})
            if 'ttwid' not in self._get_cookies(self._WEBPAGE_HOST):
                raise ExtractorError('Douyin did not provide a session cookie')

    def _uifid(self):
        cookies = self._get_cookies(self._WEBPAGE_HOST)
        for name in ('UIFID', 'UIFID_TEMP', 'uifid', 'uifid_temp'):
            cookie = cookies.get(name)
            if cookie:
                return cookie.value
        response = self._request_webpage(self._WEBPAGE_HOST, None)
        uifid = response.headers.get('x-tt-trace-host')
        if not uifid:
            raise ExtractorError('Douyin did not provide a session identifier')
        return uifid

    def _real_extract(self, url):
        video_id = self._match_id(url)
        self._prepare_session()
        uifid = self._uifid()
        timestamp = str(int(time.time()))
        query = {'aweme_id': video_id, 'aid': self._AID, 'uifid': uifid, 'timestamp': timestamp}
        encoded = urlencode(query)
        signature = hashlib.md5(
            f'{uifid}_{timestamp}_{self._SEC_SALT}_{encoded}'.encode()).hexdigest()
        query['x-secsdk-web-signature'] = signature
        data = self._download_json(
            'https://www.douyin.com/aweme/v1/web/aweme/detail/', video_id,
            'Downloading web detail JSON', query=query, fatal=False)
        detail = traverse_obj(data, ('aweme_detail', {dict}))
        if not detail:
            raise ExtractorError('Douyin returned no video detail')
        result = self._parse_aweme_video_app(detail)
        clean_formats = []
        for fmt in result.get('formats') or []:
            format_id = str(fmt.get('format_id') or '')
            note = str(fmt.get('format_note') or '').lower()
            media_url = str(fmt.get('url') or '').lower()
            if format_id.startswith('download_addr') or 'watermarked' in note or '/playwm/' in media_url:
                continue
            clean_formats.append(fmt)
        if not clean_formats:
            raise ExtractorError('Douyin only provided watermarked download formats')
        result['formats'] = clean_formats
        return result
